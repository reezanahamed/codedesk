//! Puts `aterm-helper` on a server: into `~/.aterm/bin`, only for the user, checked
//! before it can run. Nothing is downloaded on the server.

use core_common::limits::HELPER_UPLOAD_TIMEOUT;
use russh_sftp::protocol::{FileAttributes, OpenFlags};
use tokio::io::AsyncWriteExt;
use tokio::time::timeout;

use super::{BIN_DIR, BIN_DIR_SH, HOME_DIR_SH};
use crate::connection::Connection;
use crate::error::SshError;
use crate::exec::{Output, error_reason, quote};
use crate::prompt::{Answer, Prompter, Question};
use crate::sftp::open_sftp;

/// A helper for one kind of processor.
#[derive(Debug)]
pub struct HelperBinary {
    /// As `uname -m` names it.
    pub arch: &'static str,
    /// SHA-256 of `bytes` in hex, from build time.
    pub sha256: &'static str,
    /// The static program.
    pub bytes: &'static [u8],
}

/// May the app install the helper? The setting lives in `settings.json`.
pub use core_config::HelperPolicy;

/// What [`ensure`] found or did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Installed {
    Yes,
    /// The user said no.
    Declined,
    /// It can't be used here; why.
    No(String),
}

/// What is on the server.
#[derive(Debug, PartialEq, Eq)]
struct Found {
    system: String,
    machine: String,
    /// Some version was installed before, so the user has agreed.
    agreed: bool,
    /// Of our version; empty if it is missing.
    sha256: String,
    home: String,
}

/// Text before our answer: shells can print on their own.
const MARK: &str = "aterm-helper-look";

/// The helper version this app installs (the app's own version).
pub const HELPER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where our version is, for `sh`.
pub(crate) const PROGRAM: &str = concat!(
    "\"$HOME\"/",
    helper_dir!(),
    "/bin/aterm-helper-",
    env!("CARGO_PKG_VERSION")
);

/// Exit code of [`finish_script`] for a wrong checksum.
const WRONG_CHECKSUM: u32 = 3;

/// The folder exists afterwards, belongs to the user, and nobody else can enter it.
/// Not through a link: it could lead into a folder of someone else.
fn prepare_script() -> String {
    format!(
        r#"
umask 077
fail() {{ echo "$1" >&2; exit 1; }}
command -v sha256sum >/dev/null || fail "sha256sum is missing on the server"
for dir in {HOME_DIR_SH} {BIN_DIR_SH}; do
  [ -L "$dir" ] && fail "$dir is a link"
  [ -d "$dir" ] || mkdir "$dir" || exit 1
  [ -O "$dir" ] || fail "$dir belongs to someone else"
  chmod 700 "$dir" || exit 1
done
find {BIN_DIR_SH} -name '*.part' -mtime +0 -exec rm -f {{}} +
exit 0
"#
    )
}

fn look_script() -> String {
    format!(
        r#"
program={PROGRAM}
agreed=no; [ -d {BIN_DIR_SH} ] && agreed=yes
sum=; [ -x "$program" ] && sum=$(sha256sum < "$program" | cut -d' ' -f1)
printf '\n{MARK}\n%s\n%s\n%s\n%s\n%s\n' "$(uname -s)" "$(uname -m)" "$agreed" "$sum" "$HOME"
"#
    )
}

/// Checks the copy; only then it gets its name and can run.
fn finish_script(part: &str, sha256: &str) -> String {
    let part = quote(part);
    format!(
        r#"
part={part}
if [ "$(sha256sum < "$part" | cut -d' ' -f1)" != {sha256} ]; then
  rm -f "$part"; exit {WRONG_CHECKSUM}
fi
chmod 700 "$part" && mv -f "$part" {PROGRAM} && exit 0
rm -f "$part"; exit 1
"#
    )
}

fn parse(answer: &str) -> Option<Found> {
    let mut lines = answer.lines().skip_while(|line| *line != MARK).skip(1);
    let mut next = || lines.next().map(str::to_owned);
    let found = Found {
        system: next()?,
        machine: next()?,
        agreed: next()? == "yes",
        sha256: next()?,
        home: next()?,
    };
    found.home.starts_with('/').then_some(found)
}

/// Some systems call the same processor by another name.
fn arch_of(machine: &str) -> &str {
    match machine {
        "amd64" => "x86_64",
        "arm64" => "aarch64",
        other => other,
    }
}

fn binary_for<'a>(found: &Found, binaries: &'a [HelperBinary]) -> Option<&'a HelperBinary> {
    let arch = arch_of(&found.machine);
    let mut binaries = binaries.iter().filter(|_| found.system == "Linux");
    binaries.find(|binary| binary.arch == arch)
}

/// Makes sure that our version of the helper is on the server. `agreed`: the user has
/// already said yes to this server. An error means the connection is in trouble.
pub(crate) async fn ensure(
    connection: &Connection,
    prompter: &dyn Prompter,
    policy: HelperPolicy,
    agreed: bool,
    binaries: &[HelperBinary],
) -> Result<Installed, SshError> {
    if binaries.is_empty() {
        return Ok(Installed::No("this build has no helper in it".into()));
    }
    let answer = connection.run(&look_script()).await?;
    let Some(found) = parse(&answer.stdout) else {
        return Ok(Installed::No("the server can't run commands".into()));
    };
    let Some(binary) = binary_for(&found, binaries) else {
        let (system, machine) = (found.system, found.machine);
        return Ok(Installed::No(format!("no helper for {system} {machine}")));
    };
    if found.sha256 == binary.sha256 {
        return Ok(Installed::Yes);
    }
    if !agreed && !found.agreed && policy != HelperPolicy::Always {
        let bytes = binary.bytes.len();
        let question = Question::InstallHelper { bytes };
        if prompter.ask(question).await != Answer::Yes {
            return Ok(Installed::Declined);
        }
    }
    let copying = timeout(HELPER_UPLOAD_TIMEOUT, install(connection, &found, binary));
    let copied = copying.await.unwrap_or_else(|_| Err("too slow".into()));
    Ok(match copied {
        Ok(()) => {
            tracing::info!("aterm-helper installed on a server");
            Installed::Yes
        }
        Err(why) => {
            tracing::warn!(%why, "aterm-helper couldn't be installed");
            Installed::No(format!("the helper couldn't be installed: {why}"))
        }
    })
}

async fn install(
    connection: &Connection,
    found: &Found,
    binary: &HelperBinary,
) -> Result<(), String> {
    let text = |error: SshError| error.to_string();
    worked(&connection.run(&prepare_script()).await.map_err(text)?)?;
    let part = format!(
        "{}/{BIN_DIR}/{}.part",
        found.home,
        core_common::SessionId::new()
    );
    if let Err(why) = upload(connection, &part, binary.bytes).await {
        let remove = format!("rm -f {}", quote(&part));
        // Best effort; old ones are removed the next time.
        let _ = connection.run(&remove).await;
        return Err(why);
    }
    let finish = finish_script(&part, binary.sha256);
    let finished = connection.run(&finish).await.map_err(text)?;
    if finished.status == Some(WRONG_CHECKSUM) {
        return Err("the copy on the server is damaged".into());
    }
    worked(&finished)
}

fn worked(output: &Output) -> Result<(), String> {
    if output.succeeded() {
        return Ok(());
    }
    Err(error_reason(&output.stderr)
        .unwrap_or("a command failed")
        .to_owned())
}

async fn upload(connection: &Connection, path: &str, bytes: &[u8]) -> Result<(), String> {
    let text = |error: &dyn std::fmt::Display| format!("SFTP: {error}");
    // Per packet, but many are on their way at once: a slow line needs long.
    let sftp = open_sftp(connection, HELPER_UPLOAD_TIMEOUT).await;
    let sftp = sftp.map_err(|e| text(&e))?;
    let private = FileAttributes {
        permissions: Some(0o600),
        ..FileAttributes::empty()
    };
    let flags = OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE;
    let file = sftp.open_with_flags_and_attributes(path, flags, private);
    let mut file = file.await.map_err(|e| text(&e))?;
    file.write_all(bytes).await.map_err(|e| text(&e))?;
    // Errors of the last packets come here.
    file.shutdown().await.map_err(|e| text(&e))?;
    let _ = sftp.close().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BINARIES: &[HelperBinary] = &[HelperBinary {
        arch: "x86_64",
        sha256: "",
        bytes: b"",
    }];

    /// The real script, run by the shells that are installed here.
    #[test]
    fn looks_and_understands_the_answer() {
        let home = tempfile::tempdir().unwrap();
        let look = || {
            let output = std::process::Command::new("sh")
                .args(["-c", &format!("echo Welcome; {}", look_script())])
                .env("HOME", home.path())
                .output()
                .unwrap();
            parse(&String::from_utf8(output.stdout).unwrap()).unwrap()
        };
        let found = look();
        assert_eq!(found.home, home.path().to_str().unwrap());
        assert_eq!((found.agreed, found.sha256.as_str()), (false, ""));
        std::fs::create_dir_all(home.path().join(BIN_DIR)).unwrap();
        assert!(look().agreed);
        assert_eq!(parse("sh: not found"), None);
    }

    #[test]
    fn finds_the_helper_for_the_server() {
        let found = |system: &str, machine: &str| Found {
            system: system.into(),
            machine: machine.into(),
            agreed: false,
            sha256: String::new(),
            home: "/h".into(),
        };
        assert!(binary_for(&found("Linux", "amd64"), BINARIES).is_some());
        assert!(binary_for(&found("Linux", "riscv64"), BINARIES).is_none());
        assert!(binary_for(&found("FreeBSD", "amd64"), BINARIES).is_none());
        assert_eq!(arch_of("arm64"), "aarch64");
    }
}
