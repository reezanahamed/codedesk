//! A real OpenSSH server, started as the current user on 127.0.0.1 with keys of its own.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use core_common::HostId;
use core_ssh::{
    ConnectionEvents, ConnectionInfo, ConnectionState, HelperBinary, HelperState, Prompter, SshHost,
};
use russh::keys::PrivateKey;

use super::{Client, Script, new_key};

pub const LIMIT: Duration = Duration::from_secs(20);

/// `ATERMINAL_TEST_SSHD`, the unpacked one of `scripts/get-test-sshd.sh`
/// (decision #231), or the system's.
/// With `REQUIRE_SSHD_ENV` set (CI does), a missing `sshd` fails the test
/// instead of skipping it.
pub fn sshd_program() -> Option<PathBuf> {
    let unpacked =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tools/sshd/usr/sbin/sshd");
    let named = std::env::var_os("ATERMINAL_TEST_SSHD").map(PathBuf::from);
    let found = [named, Some(unpacked), Some("/usr/sbin/sshd".into())]
        .into_iter()
        .flatten()
        .find(|path| path.is_file());
    assert!(
        found.is_some() || std::env::var_os(REQUIRE_SSHD_ENV).is_none(),
        "no sshd, but {REQUIRE_SSHD_ENV} is set: install openssh-server"
    );
    found
}

/// Set in CI so the SSH tests can't be skipped without anyone noticing.
const REQUIRE_SSHD_ENV: &str = "CODEDESK_REQUIRE_SSHD";

/// The `sftp-server` that comes with `sshd` (`…/sbin/sshd` → `…/lib/openssh/`).
pub fn sftp_server_program(sshd: &Path) -> Option<PathBuf> {
    let prefix = sshd.parent()?.parent()?;
    Some(prefix.join("lib/openssh/sftp-server")).filter(|path| path.is_file())
}

pub fn user() -> String {
    let output = Command::new("id").arg("-un").output().unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

pub fn children(pid: &str) -> Vec<String> {
    let output = Command::new("pgrep").args(["-P", pid]).output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    text.lines().map(str::to_owned).collect()
}

pub struct Sshd {
    program: PathBuf,
    pub dir: tempfile::TempDir,
    pub port: u16,
    child: Child,
}

impl Sshd {
    /// `home`: the users' home folder there. Without it, it is the real one!
    pub fn new(program: PathBuf, login: &PrivateKey, home: Option<&Path>) -> Self {
        Self::with_sftp(program, login, home, None)
    }

    /// [`Sshd::new`] with SFTP in a process of its own (`sftp-server`), which a
    /// test can end without the connection; `None`: inside sshd.
    pub fn with_sftp(
        program: PathBuf,
        login: &PrivateKey,
        home: Option<&Path>,
        sftp: Option<&Path>,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let at = |name: &str| dir.path().join(name).display().to_string();
        let host_key = dir.path().join("host_key");
        let text = new_key().to_openssh(Default::default()).unwrap();
        std::fs::write(&host_key, text.as_bytes()).unwrap();
        let private = std::os::unix::fs::PermissionsExt::from_mode(0o600);
        std::fs::set_permissions(&host_key, private).unwrap();
        let public = login.public_key().to_openssh().unwrap();
        std::fs::write(dir.path().join("authorized"), public).unwrap();
        let mut config = format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nAuthorizedKeysFile {}\n\
             PidFile none\nStrictModes no\nUsePAM no\nPasswordAuthentication no\n\
             KbdInteractiveAuthentication no\nSubsystem sftp {}\n",
            at("host_key"),
            at("authorized"),
            sftp.map_or_else(
                || "internal-sftp".to_owned(),
                |path| path.display().to_string()
            ),
        );
        if let Some(home) = home {
            config += &format!("SetEnv HOME={}\n", home.display());
        }
        std::fs::write(dir.path().join("config"), config).unwrap();
        let child = Self::run(&program, &dir);
        Self {
            program,
            dir,
            port,
            child,
        }
    }

    fn run(program: &PathBuf, dir: &tempfile::TempDir) -> Child {
        Command::new(program)
            .args(["-D", "-e", "-f"])
            .arg(dir.path().join("config"))
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    pub fn start_again(&mut self) {
        self.child = Self::run(&self.program, &self.dir);
    }

    /// The server and its connections are gone at once, without a goodbye.
    pub fn stop(&mut self) {
        // A connection has two processes below the server's. Found before anything is
        // killed: without their parent they can't be found any more.
        let connections = children(&self.child.id().to_string());
        let logged_in: Vec<String> = connections.iter().flat_map(|pid| children(pid)).collect();
        for pid in connections.iter().chain(&logged_in) {
            let _ = Command::new("kill").args(["-KILL", pid]).status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    pub async fn wait_until_up(&self) {
        let deadline = Instant::now() + LIMIT;
        while std::net::TcpStream::connect(("127.0.0.1", self.port)).is_err() {
            assert!(Instant::now() < deadline, "sshd doesn't start");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

impl Drop for Sshd {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct Events {
    pub helpers: &'static [HelperBinary],
    pub states: Mutex<Vec<ConnectionState>>,
    pub helpers_seen: Mutex<Vec<HelperState>>,
    pub script: Arc<Script>,
}

impl ConnectionEvents for Events {
    fn state(&self, info: ConnectionInfo) {
        self.helpers_seen.lock().unwrap().push(info.helper);
        self.states.lock().unwrap().push(info.state);
    }
    fn prompter(&self, _: &SshHost) -> Arc<dyn Prompter> {
        Arc::clone(&self.script) as Arc<dyn Prompter>
    }
    fn helper_binaries(&self) -> &'static [HelperBinary] {
        self.helpers
    }
}

impl Events {
    /// Waits until it was connected `times` times.
    pub async fn connected(&self, times: usize) {
        let deadline = Instant::now() + LIMIT;
        loop {
            let states = self.states.lock().unwrap().clone();
            let connected = |state: &&ConnectionState| **state == ConnectionState::Connected;
            if states.iter().filter(connected).count() >= times {
                return;
            }
            assert!(Instant::now() < deadline, "{states:?}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

impl Sshd {
    pub fn host(&self, client: &Client, key: &PrivateKey) -> SshHost {
        SshHost {
            id: HostId::new(),
            name: "real".into(),
            host: "127.0.0.1".into(),
            port: self.port,
            user: user(),
            auth: client.write_key(key),
        }
    }
}
