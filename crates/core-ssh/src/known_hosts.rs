//! Checks server keys against `known_hosts` and saves new ones.
//!
//! Not russh's own check, because that one (0.65) says "unknown" instead of
//! "changed" when a known server shows another type of key, and treats a file it
//! can't read as empty. It also doesn't know `@revoked`, wildcards and `!`.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use core_common::{create_private_dir, write_atomic};
use hmac::{Hmac, KeyInit, Mac};
use russh::keys::{Algorithm, HashAlg, PublicKey, PublicKeyBase64, parse_public_key_base64};
use serde::Serialize;
use sha1::Sha1;

use crate::config::read_text;
use crate::error::SshError;
use crate::hosts::DEFAULT_PORT;
use crate::pattern;

/// Keys every user of this computer trusts (managed by its admin).
const SYSTEM_FILE: &str = "/etc/ssh/ssh_known_hosts";
const REVOKED: &str = "@revoked";
const HASH_PREFIX: &str = "|1|";

/// `add` and `replace` one after the other: `replace` reads and writes the whole
/// file, so a line added in between would be lost (review 12.11b #6).
static WRITING: Mutex<()> = Mutex::new(());

/// A key as shown to the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedKey {
    /// Type of the key, e.g. `ED25519`.
    pub algorithm: String,
    /// `SHA256:…`, the same text as `ssh-keygen -l` prints.
    pub fingerprint: String,
}

impl From<&PublicKey> for SavedKey {
    fn from(key: &PublicKey) -> Self {
        let algorithm = match key.algorithm() {
            Algorithm::Ed25519 => "ED25519".to_owned(),
            Algorithm::Rsa { .. } => "RSA".to_owned(),
            Algorithm::Ecdsa { .. } => "ECDSA".to_owned(),
            other => other.to_string(),
        };
        Self {
            algorithm,
            fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        }
    }
}

/// What `known_hosts` says about a server's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Saved: fine.
    Known,
    /// Nothing saved for this server.
    Unknown,
    /// Other keys are saved for this server, not this one.
    Changed(Vec<SavedKey>),
    /// This key must never be trusted.
    Revoked,
}

/// One usable line.
struct Entry<'a> {
    hosts: &'a str,
    revoked: bool,
    key: PublicKey,
}

/// Lines with a key. Comments, `@cert-authority` (we don't ask servers for
/// certificates) and lines that can't be read are left out.
fn parse_line(line: &str) -> Option<Entry<'_>> {
    let mut fields = line.split_whitespace();
    let first = fields.next().filter(|field| !field.starts_with('#'))?;
    let (revoked, hosts) = match first {
        REVOKED => (true, fields.next()?),
        marker if marker.starts_with('@') => return None,
        hosts => (false, hosts),
    };
    let _key_type = fields.next()?;
    let key = parse_public_key_base64(fields.next()?).ok()?;
    Some(Entry {
        hosts,
        revoked,
        key,
    })
}

/// `host`, or `[host]:port` for other ports than 22.
fn host_name(host: &str, port: u16) -> String {
    let host = host.to_ascii_lowercase();
    if port == DEFAULT_PORT {
        host
    } else {
        format!("[{host}]:{port}")
    }
}

fn hash_matches(entry: &str, name: &str) -> bool {
    let decode = || {
        let (salt, hash) = entry.strip_prefix(HASH_PREFIX)?.split_once('|')?;
        Some((BASE64.decode(salt).ok()?, BASE64.decode(hash).ok()?))
    };
    let Some((salt, hash)) = decode() else {
        return false;
    };
    Hmac::<Sha1>::new_from_slice(&salt).is_ok_and(|mac| {
        mac.chain_update(name.as_bytes())
            .verify_slice(&hash)
            .is_ok()
    })
}

fn hosts_match(hosts: &str, name: &str) -> bool {
    if hosts.starts_with(HASH_PREFIX) {
        hash_matches(hosts, name)
    } else {
        pattern::list_matches(hosts.split(','), name)
    }
}

/// The user's `known_hosts` file plus read-only ones.
#[derive(Debug, Clone)]
pub struct KnownHosts {
    user_file: PathBuf,
    other_files: Vec<PathBuf>,
}

impl KnownHosts {
    /// The files OpenSSH uses, with `ssh_dir` = `~/.ssh`.
    #[must_use]
    pub fn new(ssh_dir: &Path) -> Self {
        Self {
            user_file: ssh_dir.join("known_hosts"),
            other_files: vec![ssh_dir.join("known_hosts2"), PathBuf::from(SYSTEM_FILE)],
        }
    }

    /// Only this file.
    #[must_use]
    pub fn only(user_file: PathBuf) -> Self {
        Self {
            user_file,
            other_files: Vec::new(),
        }
    }

    /// Keys saved for this server: `(key, revoked)`.
    fn saved(&self, host: &str, port: u16) -> Result<Vec<(PublicKey, bool)>, SshError> {
        let name = host_name(host, port);
        let mut result = Vec::new();
        for file in std::iter::once(&self.user_file).chain(&self.other_files) {
            let text = read_or_empty(file)?;
            result.extend(
                text.lines()
                    .filter_map(parse_line)
                    .filter(|entry| hosts_match(entry.hosts, &name))
                    .map(|entry| (entry.key, entry.revoked)),
            );
        }
        Ok(result)
    }

    /// Is this the key we know? A file that can't be read is an error: it must
    /// never look like "first time".
    pub fn check(&self, host: &str, port: u16, key: &PublicKey) -> Result<Verdict, SshError> {
        let saved = self.saved(host, port)?;
        let same = |other: &PublicKey| other.key_data() == key.key_data();
        if saved.iter().any(|(other, revoked)| *revoked && same(other)) {
            return Ok(Verdict::Revoked);
        }
        let trusted: Vec<_> = saved
            .iter()
            .filter(|(_, revoked)| !revoked)
            .map(|(key, _)| key)
            .collect();
        Ok(if trusted.iter().any(|other| same(other)) {
            Verdict::Known
        } else if trusted.is_empty() {
            Verdict::Unknown
        } else {
            let mut saved: Vec<SavedKey> = Vec::new();
            for key in trusted.into_iter().map(SavedKey::from) {
                // The same key can be in several lines and files.
                if !saved.contains(&key) {
                    saved.push(key);
                }
            }
            Verdict::Changed(saved)
        })
    }

    /// Types of the keys saved for this server. They are asked for first, because a
    /// server can have several keys and we may know only one of them.
    pub fn algorithms(&self, host: &str, port: u16) -> Result<Vec<Algorithm>, SshError> {
        let saved = self.saved(host, port)?;
        Ok(saved
            .into_iter()
            .filter(|(_, revoked)| !revoked)
            .map(|(key, _)| key.algorithm())
            .collect())
    }

    /// Saves the key in the user's file.
    pub fn add(&self, host: &str, port: u16, key: &PublicKey) -> Result<(), SshError> {
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let fail = |error| SshError::file(&self.user_file, error);
        if let Some(dir) = self.user_file.parent() {
            create_private_dir(dir).map_err(fail)?;
        }
        let mut options = OpenOptions::new();
        options.read(true).append(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&self.user_file).map_err(fail)?;
        let mut line = String::new();
        // The last line may have no line end.
        if file.seek(SeekFrom::End(-1)).is_ok() {
            let mut last = [0];
            file.read_exact(&mut last).map_err(fail)?;
            if last != *b"\n" {
                line.push('\n');
            }
        }
        line.push_str(&new_line(&host_name(host, port), key));
        file.write_all(line.as_bytes()).map_err(fail)
    }

    /// The user confirmed that the server has a new key: forget the old ones in the
    /// user's file, save this one. Wildcard lines and other files stay as they are.
    pub fn replace(&self, host: &str, port: u16, key: &PublicKey) -> Result<(), SshError> {
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let name = host_name(host, port);
        let text = fs::read(&self.user_file).or_else(|error| match error.kind() {
            ErrorKind::NotFound => Ok(Vec::new()),
            _ => Err(SshError::file(&self.user_file, error)),
        })?;
        // Byte lines: other lines must stay exactly the same, whatever is in them.
        let mut kept: Vec<u8> = Vec::with_capacity(text.len());
        for line in text.split_inclusive(|byte| *byte == b'\n') {
            match std::str::from_utf8(line) {
                Ok(text) => kept.extend_from_slice(without_host(text, &name).as_bytes()),
                Err(_) => kept.extend_from_slice(line),
            }
        }
        if kept.last().is_some_and(|byte| *byte != b'\n') {
            kept.push(b'\n');
        }
        kept.extend_from_slice(new_line(&name, key).as_bytes());
        // One write: if it fails the old key must still be there, or the next
        // connection would look like the first one.
        let fail = |error| SshError::file(&self.user_file, error);
        if let Some(dir) = self.user_file.parent() {
            create_private_dir(dir).map_err(fail)?;
        }
        write_atomic(&self.user_file, &kept).map_err(fail)
    }
}

fn new_line(name: &str, key: &PublicKey) -> String {
    format!("{name} {} {}\n", key.algorithm(), key.public_key_base64())
}

/// The line without this host: empty if it was the only one.
fn without_host(line: &str, name: &str) -> String {
    let keep = || line.to_owned();
    let Some(entry) = parse_line(line).filter(|e| !e.revoked && hosts_match(e.hosts, name)) else {
        return keep();
    };
    if entry.hosts.starts_with(HASH_PREFIX) {
        return String::new();
    }
    let others: Vec<_> = entry
        .hosts
        .split(',')
        .filter(|host| !host.eq_ignore_ascii_case(name))
        .collect();
    if others.iter().all(|host| host.starts_with('!')) {
        return String::new();
    }
    line.replacen(entry.hosts, &others.join(","), 1)
}

fn read_or_empty(path: &Path) -> Result<String, SshError> {
    match fs::metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        _ => read_text(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Public test keys (from russh's and OpenSSH's own tests; nobody uses them).
    const ED_1: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ";
    const ED_2: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIA6rWI3G2sz07DnfFlrouTcysQlj2P+jpNSOEWD9OJ3X";
    const ED_3: &str = "AAAAC3NzaC1lZDI1NTE5AAAAILIG2T/B0l0gaqj3puu510tu9N1OkQ4znY3LYuEm5zCF";
    /// `example.com`, hashed, as in russh's test.
    const HASHED: &str = "|1|O33ESRMWPVkMYIwJ1Uw+n877jTo=|nuuC5vEqXlEZ/8BXQR7m619W6Ak=";

    fn key(base64: &str) -> PublicKey {
        parse_public_key_base64(base64).unwrap()
    }

    fn ecdsa() -> PublicKey {
        use russh::keys::{EcdsaCurve, PrivateKey};
        let algorithm = Algorithm::Ecdsa {
            curve: EcdsaCurve::NistP256,
        };
        PrivateKey::random(&mut russh::keys::key::safe_rng(), algorithm)
            .unwrap()
            .public_key()
            .clone()
    }

    fn with(text: &str) -> (tempfile::TempDir, KnownHosts) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("known_hosts");
        fs::write(&file, text).unwrap();
        (dir, KnownHosts::only(file))
    }

    #[test]
    fn known_unknown_and_changed() {
        let (_dir, hosts) = with(&format!("# c\nweb,10.0.0.1\tssh-ed25519  {ED_1} me@x\n"));
        assert_eq!(hosts.check("WEB", 22, &key(ED_1)).unwrap(), Verdict::Known);
        assert_eq!(
            hosts.check("10.0.0.1", 22, &key(ED_1)).unwrap(),
            Verdict::Known
        );
        assert_eq!(hosts.check("db", 22, &key(ED_1)).unwrap(), Verdict::Unknown);
        assert_eq!(
            hosts.check("web", 2222, &key(ED_1)).unwrap(),
            Verdict::Unknown
        );
        assert_eq!(
            hosts.check("web", 22, &key(ED_2)).unwrap(),
            Verdict::Changed(vec![SavedKey::from(&key(ED_1))])
        );
    }

    #[test]
    fn a_key_saved_twice_is_shown_once() {
        // As in the user's file and the system's, or a hashed and a plain line.
        let (_dir, hosts) = with(&format!(
            "web ssh-ed25519 {ED_1}\nweb ssh-ed25519 {ED_3}\nweb,other ssh-ed25519 {ED_1}\n"
        ));
        assert_eq!(
            hosts.check("web", 22, &key(ED_2)).unwrap(),
            Verdict::Changed(vec![SavedKey::from(&key(ED_1)), SavedKey::from(&key(ED_3))])
        );
    }

    #[test]
    fn another_key_type_counts_as_changed() {
        let (_dir, hosts) = with(&format!("web ssh-ed25519 {ED_1}\n"));
        assert!(matches!(
            hosts.check("web", 22, &ecdsa()).unwrap(),
            Verdict::Changed(_)
        ));
        assert_eq!(hosts.algorithms("web", 22).unwrap(), [Algorithm::Ed25519]);
    }

    #[test]
    fn hashed_wildcard_negated_and_revoked() {
        let (_dir, hosts) = with(&format!(
            "{HASHED} ssh-ed25519 {ED_3}\n*.lan,!bad.lan ssh-ed25519 {ED_1}\n@revoked * ssh-ed25519 {ED_2}\n@cert-authority * ssh-ed25519 {ED_3}\nbroken line\n"
        ));
        let check = |host, k| hosts.check(host, 22, &key(k)).unwrap();
        assert_eq!(check("example.com", ED_3), Verdict::Known);
        assert_eq!(check("pi.lan", ED_1), Verdict::Known);
        assert_eq!(check("bad.lan", ED_1), Verdict::Unknown);
        assert_eq!(check("pi.lan", ED_2), Verdict::Revoked);
        assert_eq!(check("other", ED_3), Verdict::Unknown);
    }

    #[test]
    fn unreadable_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        // A folder instead of a file: exists, but can't be read.
        let hosts = KnownHosts::only(dir.path().to_path_buf());
        assert!(hosts.check("web", 22, &key(ED_1)).is_err());
    }

    #[test]
    fn add_creates_a_private_file_and_keeps_old_lines() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let ssh = dir.path().join(".ssh");
        let hosts = KnownHosts::only(ssh.join("known_hosts"));
        hosts.add("web", 2222, &key(ED_1)).unwrap();
        let file = ssh.join("known_hosts");
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&ssh), mode(&file)), (0o700, 0o600));
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            format!("[web]:2222 ssh-ed25519 {ED_1}\n")
        );
        fs::write(&file, "old line without end").unwrap();
        hosts.add("db", 22, &key(ED_2)).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            format!("old line without end\ndb ssh-ed25519 {ED_2}\n")
        );
        assert_eq!(hosts.check("db", 22, &key(ED_2)).unwrap(), Verdict::Known);
    }

    /// Lines added while another host's key is replaced stay (review 12.11b #6).
    #[test]
    fn add_and_replace_at_the_same_time_lose_nothing() {
        const ADDED: usize = 40;
        let dir = tempfile::tempdir().unwrap();
        let hosts = KnownHosts::only(dir.path().join("known_hosts"));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..ADDED {
                    hosts.replace("db", 22, &key(ED_2)).unwrap();
                }
            });
            for n in 0..ADDED {
                hosts.add(&format!("web{n}"), 22, &key(ED_1)).unwrap();
            }
        });
        for n in 0..ADDED {
            let verdict = hosts.check(&format!("web{n}"), 22, &key(ED_1)).unwrap();
            assert_eq!(verdict, Verdict::Known, "web{n}");
        }
    }

    #[test]
    fn replace_only_touches_this_host() {
        let (dir, hosts) = with(&format!(
            "# note\nweb,db ssh-ed25519 {ED_1} c\nweb ssh-ed25519 {ED_3}\n* ssh-ed25519 {ED_3}\n[web]:23 ssh-ed25519 {ED_1}\n"
        ));
        hosts.replace("web", 22, &key(ED_2)).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("known_hosts")).unwrap(),
            format!(
                "# note\ndb ssh-ed25519 {ED_1} c\n* ssh-ed25519 {ED_3}\n[web]:23 ssh-ed25519 {ED_1}\nweb ssh-ed25519 {ED_2}\n"
            )
        );
        assert_eq!(hosts.check("web", 22, &key(ED_2)).unwrap(), Verdict::Known);
        assert_eq!(hosts.check("db", 22, &key(ED_1)).unwrap(), Verdict::Known);
    }

    /// A read-only file can be replaced but not appended to: with two separate
    /// writes the old key would be gone and the new one not saved.
    #[test]
    fn replace_is_one_step() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, hosts) = with(&format!("web ssh-ed25519 {ED_1}\n"));
        let file = dir.path().join("known_hosts");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o400)).unwrap();
        let _ = hosts.replace("web", 22, &key(ED_2));
        assert_ne!(
            hosts.check("web", 22, &key(ED_3)).unwrap(),
            Verdict::Unknown
        );
    }

    #[test]
    fn replace_forgets_hashed_lines() {
        let (dir, hosts) = with(&format!("{HASHED} ssh-ed25519 {ED_3}\n"));
        hosts.replace("example.com", 22, &key(ED_1)).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("known_hosts")).unwrap(),
            format!("example.com ssh-ed25519 {ED_1}\n")
        );
    }

    #[test]
    fn shown_like_ssh_keygen() {
        let shown = SavedKey::from(&key(ED_1));
        assert_eq!(shown.algorithm, "ED25519");
        assert!(shown.fingerprint.starts_with("SHA256:"));
        assert!(!shown.fingerprint.ends_with('='));
    }
}
