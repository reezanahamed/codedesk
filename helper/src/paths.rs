//! Where the socket is: `~/.aterm/run/`, only for the user.

use std::fs::{self, DirBuilder, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use core_common::limits::HELPER_HOST_MAX_CHARS;
use core_helper_proto::PROTOCOL_VERSION;

use crate::error::{Context, HelperError};

/// The helper's folder in the home folder. The app knows it, too.
const FOLDER: &str = ".aterm";
const RUN_FOLDER: &str = "run";
const ONLY_USER: u32 = 0o700;

/// Different on every installed system; some have none.
const MACHINE_ID: &str = "/etc/machine-id";

/// The files of one daemon.
#[derive(Debug, Clone)]
pub struct Paths {
    /// Where apps connect.
    pub socket: PathBuf,
    /// Locked as long as the daemon runs.
    pub lock: PathBuf,
}

impl Paths {
    /// Creates the folder if needed and makes sure nobody else can enter it.
    pub fn prepare() -> Result<Self, HelperError> {
        let home = std::env::var_os("HOME").filter(|home| !home.is_empty());
        let folder = PathBuf::from(home.ok_or(HelperError::NoHome)?).join(FOLDER);
        private_folder(&folder)?;
        let run = folder.join(RUN_FOLDER);
        private_folder(&run)?;
        let host = rustix::system::uname();
        let machine_id = fs::read(MACHINE_ID).unwrap_or_default();
        let host = host.nodename().to_string_lossy();
        Ok(Self::in_folder(&run, &host, &machine_id))
    }

    /// One daemon per protocol version, and per computer: several servers can share one
    /// home folder, but not a socket.
    ///
    /// The readable part is cut; the checksum keeps the names apart.
    fn in_folder(run: &Path, host: &str, machine_id: &[u8]) -> Self {
        let checksum = checksum(&[host.as_bytes(), machine_id].join(&0));
        let host: String = host
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || "-.".contains(*c))
            .take(HELPER_HOST_MAX_CHARS)
            .collect();
        let name = format!("v{PROTOCOL_VERSION}-{host}-{checksum:016x}");
        Self {
            socket: run.join(format!("{name}.sock")),
            lock: run.join(format!("{name}.lock")),
        }
    }
}

/// FNV-1a. Not the standard library's: helpers built with another Rust version must find
/// the same name.
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn private_folder(path: &Path) -> Result<(), HelperError> {
    match DirBuilder::new().mode(ONLY_USER).create(path) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
            return Err(error).context("couldn't create the helper's folder");
        }
        _ => {}
    }
    // Not through a link: it could lead into a folder of someone else.
    let found = fs::symlink_metadata(path).context("couldn't check the helper's folder")?;
    if !found.is_dir() || found.uid() != rustix::process::geteuid().as_raw() {
        return Err(HelperError::UnsafeFolder(path.to_path_buf()));
    }
    fs::set_permissions(path, Permissions::from_mode(ONLY_USER))
        .context("couldn't protect the helper's folder")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn socket(host: &str, machine_id: &str) -> String {
        let paths = Paths::in_folder(Path::new("/r"), host, machine_id.as_bytes());
        paths.socket.to_str().unwrap().to_owned()
    }

    #[test]
    fn names_are_short_and_plain() {
        let name = socket("my host/../x.example.org-and-very-long", "1");
        assert!(name.starts_with("/r/v1-myhost..x.exampl-"), "{name}");
        assert_eq!(name.len(), "/r/v1-.sock".len() + 16 + 1 + 16);
        // Known values of FNV-1a.
        assert_eq!(checksum(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(checksum(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn computers_that_share_a_home_folder_have_their_own_socket() {
        let first = socket("worker-prod-eu-central-1-001", "1");
        assert_eq!(first, socket("worker-prod-eu-central-1-001", "1"));
        assert_ne!(first, socket("worker-prod-eu-central-1-002", "1"));
        assert_ne!(first, socket("worker-prod-eu-central-1-001", "2"));
    }

    #[test]
    fn open_folders_are_closed_and_links_refused() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("run");
        fs::create_dir(&folder).unwrap();
        fs::set_permissions(&folder, Permissions::from_mode(0o755)).unwrap();
        private_folder(&folder).unwrap();
        assert_eq!(fs::metadata(&folder).unwrap().mode() & 0o777, ONLY_USER);

        let link = temp.path().join("link");
        std::os::unix::fs::symlink(&folder, &link).unwrap();
        let refused = private_folder(&link);
        assert!(matches!(refused, Err(HelperError::UnsafeFolder(_))));
    }
}
