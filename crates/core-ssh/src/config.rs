//! Reads the hosts in `~/.ssh/config` (never writes it).
//!
//! An own small parser, because `ssh2-config` 0.9 applied the settings of `Match`
//! blocks to other hosts and gave up on the whole file after one bad line.
//! Supported: `Host`, `HostName`, `User`, `Port`, `IdentityFile`, `Include`. `Match`
//! blocks are skipped, except `Match all`. As in OpenSSH the first value wins.

use std::fs;
use std::path::{Path, PathBuf};

use core_common::HostId;
use core_common::limits::{SSH_FILE_MAX_BYTES, SSH_INCLUDE_MAX_DEPTH};
use serde::Serialize;

use crate::error::SshError;
use crate::hosts::{AuthMethod, DEFAULT_PORT, SshHost};
use crate::pattern;

/// One host from `~/.ssh/config`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigHost {
    /// The name after `Host`.
    pub alias: String,
    /// Address to connect to.
    pub host: String,
    /// TCP port.
    pub port: u16,
    /// User, if the file names one.
    pub user: Option<String>,
    /// First key file, if the file names one.
    pub identity_file: Option<String>,
    /// The host is only reachable through another one (`ProxyJump` or
    /// `ProxyCommand`), which the app can't do yet.
    pub needs_proxy: bool,
}

/// Key files OpenSSH tries by itself, best first.
const DEFAULT_KEYS: [&str; 3] = ["id_ed25519", "id_ecdsa", "id_rsa"];

/// How to log in when nothing is said: the user's usual key, else the SSH agent.
/// (A key file is also looked up in the agent.)
#[must_use]
pub fn default_auth(ssh_dir: &Path) -> AuthMethod {
    DEFAULT_KEYS
        .iter()
        .find(|name| ssh_dir.join(name).is_file())
        .map_or(AuthMethod::Agent, |name| AuthMethod::Key {
            path: format!("~/.ssh/{name}"),
        })
}

impl ConfigHost {
    /// As a host that can be saved. `user`: the name on this computer, which OpenSSH
    /// uses when the file names none.
    #[must_use]
    pub fn to_host(&self, user: &str, default_auth: &AuthMethod) -> SshHost {
        SshHost {
            id: HostId::new(),
            name: self.alias.clone(),
            host: self.host.clone(),
            port: self.port,
            user: self.user.clone().unwrap_or_else(|| user.to_owned()),
            auth: match &self.identity_file {
                Some(path) => AuthMethod::Key { path: path.clone() },
                None => default_auth.clone(),
            },
        }
    }
}

/// Settings that count when every condition fits the host.
#[derive(Debug, Clone)]
struct Section {
    /// Pattern lists of the `Host` line and of the `Host` lines around an `Include`.
    conditions: Vec<Vec<String>>,
    /// Lower-case keyword and value.
    settings: Vec<(String, String)>,
    /// In a `Match` block: never counts.
    skipped: bool,
}

impl Section {
    fn fits(&self, alias: &str) -> bool {
        !self.skipped
            && self
                .conditions
                .iter()
                .all(|list| pattern::list_matches(list.iter().map(String::as_str), alias))
    }
}

/// The hosts in `ssh_dir/config`. No file means no hosts.
pub fn read_config(ssh_dir: &Path) -> Result<Vec<ConfigHost>, SshError> {
    let path = ssh_dir.join("config");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = read_text(&path)?;
    let mut sections = Vec::new();
    parse(&text, ssh_dir, &[], 0, &mut sections);
    Ok(aliases(&sections)
        .into_iter()
        .map(|alias| resolve(alias, &sections))
        .collect())
}

/// A text file of the user, if it isn't unreasonably big.
pub(crate) fn read_text(path: &Path) -> Result<String, SshError> {
    let size = fs::metadata(path)
        .map_err(|error| SshError::file(path, error))?
        .len();
    if size > SSH_FILE_MAX_BYTES {
        return Err(SshError::file(path, "the file is too large"));
    }
    let bytes = fs::read(path).map_err(|error| SshError::file(path, error))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn parse(
    text: &str,
    ssh_dir: &Path,
    around: &[Vec<String>],
    depth: usize,
    sections: &mut Vec<Section>,
) {
    let section = |conditions: Vec<Vec<String>>, skipped| Section {
        conditions,
        settings: Vec::new(),
        skipped,
    };
    let mut current = section(around.to_vec(), false);
    for line in text.lines() {
        let Some((keyword, rest)) = split_keyword(line) else {
            continue;
        };
        match keyword.as_str() {
            "host" => {
                let mut conditions = around.to_vec();
                conditions.push(words(rest));
                sections.push(std::mem::replace(&mut current, section(conditions, false)));
            }
            "match" => {
                let always = rest.trim().eq_ignore_ascii_case("all");
                let next = section(around.to_vec(), !always);
                sections.push(std::mem::replace(&mut current, next));
            }
            "include" if !current.skipped && depth < SSH_INCLUDE_MAX_DEPTH => {
                // Settings after the `Include` come later, so they go in a new section.
                let next = section(current.conditions.clone(), false);
                let before = std::mem::replace(&mut current, next);
                let conditions = before.conditions.clone();
                sections.push(before);
                for file in words(rest).iter().flat_map(|w| included(w, ssh_dir)) {
                    match read_text(&file) {
                        Ok(text) => parse(&text, ssh_dir, &conditions, depth + 1, sections),
                        Err(error) => tracing::debug!(%error, "ssh config include skipped"),
                    }
                }
            }
            "include" => {}
            _ => {
                if let Some(value) = words(rest).into_iter().next() {
                    current.settings.push((keyword, value));
                }
            }
        }
    }
    sections.push(current);
}

/// `Keyword value`, `Keyword=value`; `None` for empty lines and comments.
fn split_keyword(line: &str) -> Option<(String, &str)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let end = line.find(|c: char| c.is_whitespace() || c == '=')?;
    let rest = line[end..].trim_start();
    let rest = rest.strip_prefix('=').unwrap_or(rest);
    Some((line[..end].to_ascii_lowercase(), rest.trim()))
}

/// Words separated by spaces; `"…"` keeps spaces; a word that starts with `#` starts a comment.
fn words(text: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&first) = chars.peek() {
        if first.is_whitespace() {
            chars.next();
            continue;
        }
        if first == '#' {
            break;
        }
        let (mut word, mut quoted) = (String::new(), false);
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() && !quoted {
                break;
            }
            chars.next();
            if c == '"' {
                quoted = !quoted;
            } else {
                word.push(c);
            }
        }
        result.push(word);
    }
    result
}

/// `~/…` with the real home folder (the folder above `~/.ssh`).
pub(crate) fn expand_home(path: &str, home: &Path) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(path),
    }
}

/// The files an `Include` word means, sorted. Wildcards only work in the file name.
fn included(word: &str, ssh_dir: &Path) -> Vec<PathBuf> {
    let home = ssh_dir.parent().unwrap_or(ssh_dir);
    // `join` keeps an absolute path as it is.
    let path = ssh_dir.join(expand_home(word, home));
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return Vec::new();
    };
    if !pattern::is_wildcard(name) {
        return vec![path];
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| {
            entry.file_name().to_str().is_some_and(|file| {
                // As in the shell, `*` doesn't find hidden files.
                pattern::matches(name, file) && (name.starts_with('.') || !file.starts_with('.'))
            })
        })
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    files
}

/// Names that can be connected to: no wildcards, no negation, each once.
fn aliases(sections: &[Section]) -> Vec<&str> {
    let mut result: Vec<&str> = Vec::new();
    for section in sections.iter().filter(|section| !section.skipped) {
        for name in section.conditions.last().into_iter().flatten() {
            let usable = !name.starts_with('!') && !pattern::is_wildcard(name);
            if usable && !result.contains(&name.as_str()) && section.fits(name) {
                result.push(name);
            }
        }
    }
    result
}

fn resolve(alias: &str, sections: &[Section]) -> ConfigHost {
    let first = |keyword: &str| {
        sections
            .iter()
            .filter(|section| section.fits(alias))
            .flat_map(|section| &section.settings)
            .find(|(key, _)| key == keyword)
            .map(|(_, value)| value.as_str())
    };
    ConfigHost {
        alias: alias.to_owned(),
        host: first("hostname").map_or_else(|| alias.to_owned(), |name| name.replace("%h", alias)),
        port: first("port")
            .and_then(|port| port.parse().ok())
            .filter(|port| *port != 0)
            .unwrap_or(DEFAULT_PORT),
        user: first("user").map(str::to_owned),
        identity_file: first("identityfile")
            .map(|path| path.replace("%d", "~"))
            // Other placeholders aren't known here.
            .filter(|path| !path.contains('%') && !path.eq_ignore_ascii_case("none")),
        needs_proxy: needs_proxy(alias, sections),
    }
}

/// As OpenSSH: the first `ProxyCommand` (also `none`) ends the search, `ProxyJump none`
/// only turns off later `ProxyJump` lines.
fn needs_proxy(alias: &str, sections: &[Section]) -> bool {
    let mut jump_seen = false;
    let settings = sections
        .iter()
        .filter(|section| section.fits(alias))
        .flat_map(|section| &section.settings);
    for (keyword, value) in settings {
        let is_set = !value.eq_ignore_ascii_case("none");
        match keyword.as_str() {
            "proxycommand" => return is_set,
            "proxyjump" if !jump_seen => {
                if is_set {
                    return true;
                }
                jump_seen = true;
            }
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(files: &[(&str, &str)]) -> Vec<ConfigHost> {
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        for (name, text) in files {
            let path = ssh.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        read_config(&ssh).unwrap()
    }

    fn one(text: &str) -> ConfigHost {
        read(&[("config", text)]).remove(0)
    }

    #[test]
    fn no_file_means_no_hosts() {
        assert!(read(&[]).is_empty());
    }

    #[test]
    fn reads_hosts_and_defaults() {
        let hosts = read(&[(
            "config",
            "# my servers\nHost prod staging\n  HostName=203.0.113.10\n  User dev\n  port 2222\n  IdentityFile \"~/.ssh/my key\" # comment\n\nHost pi\nHost *\n  User everyone\n",
        )]);
        assert_eq!(hosts.len(), 3);
        assert_eq!(
            hosts[0],
            ConfigHost {
                alias: "prod".into(),
                host: "203.0.113.10".into(),
                port: 2222,
                user: Some("dev".into()),
                identity_file: Some("~/.ssh/my key".into()),
                needs_proxy: false,
            }
        );
        assert_eq!(hosts[1].alias, "staging");
        assert_eq!((hosts[2].host.as_str(), hosts[2].port), ("pi", 22));
        assert_eq!(hosts[2].user.as_deref(), Some("everyone"));
    }

    #[test]
    fn first_value_wins() {
        let host = one("User first\nHost web\n  User second\n  HostName %h.example.com\n");
        assert_eq!(host.user.as_deref(), Some("first"));
        assert_eq!(host.host, "web.example.com");
    }

    #[test]
    fn match_blocks_never_leak_into_hosts() {
        let host =
            one("Host web\n  HostName 10.0.0.1\nMatch host other\n  User root\n  Port 9999\n");
        assert_eq!((host.user, host.port), (None, 22));
        let host = one("Host web\nMatch all\n  User everyone\n");
        assert_eq!(host.user.as_deref(), Some("everyone"));
    }

    #[test]
    fn one_bad_line_does_not_hide_the_rest() {
        let hosts = read(&[(
            "config",
            "Host x\n  Port abc\n  Nonsense\nHost web\n  Port 23\n",
        )]);
        assert_eq!((hosts[0].port, hosts[1].port), (22, 23));
    }

    #[test]
    fn negated_hosts_and_proxies() {
        let hosts = read(&[(
            "config",
            "Host a b\n  ProxyJump none\nHost * !b\n  ProxyCommand nc %h %p\n",
        )]);
        assert!(hosts[0].needs_proxy);
        assert!(!hosts[1].needs_proxy);
    }

    /// Same results as `ssh -G` (OpenSSH 9.6).
    #[test]
    fn proxy_settings_count_in_order() {
        let needs = |text: &str| one(text).needs_proxy;
        let rest = "Host *\n  ProxyJump bastion\n";
        assert!(!needs(&format!("Host a\n  ProxyCommand none\n{rest}")));
        assert!(!needs(&format!("Host a\n  ProxyJump none\n{rest}")));
        assert!(needs(&format!("Host a\n{rest}")));
        assert!(needs("Host a\n  ProxyJump none\n  ProxyCommand nc x\n"));
        assert!(needs("Host a\n  ProxyJump j\n  ProxyCommand none\n"));
    }

    #[test]
    fn includes_files_relative_to_the_ssh_folder() {
        let hosts = read(&[
            ("config", "Include conf.d/*\nInclude missing\nHost last\n"),
            ("conf.d/b", "Host two\n"),
            ("conf.d/a", "Host one\n  User x\n"),
            ("conf.d/.hidden", "Host hidden\n"),
        ]);
        let names: Vec<_> = hosts.iter().map(|host| host.alias.as_str()).collect();
        assert_eq!(names, ["one", "two", "last"]);
    }

    #[test]
    fn include_inside_a_host_only_counts_for_it() {
        let hosts = read(&[
            ("config", "Host web\n  Include extra\n  Port 23\nHost db\n"),
            ("extra", "User webuser\n"),
        ]);
        assert_eq!(hosts[0].user.as_deref(), Some("webuser"));
        assert_eq!(hosts[0].port, 23);
        assert_eq!(hosts[1].user, None);
    }

    #[test]
    fn a_file_that_includes_itself_ends() {
        let hosts = read(&[("config", "Include config\nHost web\n")]);
        assert_eq!(hosts.len(), 1);
    }
}
