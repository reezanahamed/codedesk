//! Processes of a local session: find them, signal them, know when they are gone.
//!
//! Signals must never reach a process of someone else. A process id can be given
//! to a new process once the old one is gone, so on Linux a [`ProcessHandle`]
//! holds a `pidfd`: it stays tied to the one process it was opened for.

use crate::error::PtyError;

/// One process that belongs to a session.
#[derive(Debug)]
pub(crate) struct ProcessHandle {
    #[cfg_attr(not(unix), allow(dead_code))]
    pid: u32,
    /// `None` on systems without `pidfd` (Linux before 5.3, macOS).
    #[cfg(target_os = "linux")]
    fd: Option<std::os::fd::OwnedFd>,
}

#[cfg(unix)]
impl ProcessHandle {
    /// `pid` must be a child that has not been waited for yet.
    pub(crate) fn of_child(pid: u32) -> Self {
        Self {
            pid,
            #[cfg(target_os = "linux")]
            fd: linux::open(pid),
        }
    }

    /// SIGHUP, like closing a terminal window: shells pass it on to their jobs.
    pub(crate) fn hang_up(&self) -> Result<(), PtyError> {
        self.signal(rustix::process::Signal::HUP)
    }

    /// SIGKILL for programs that ignore the hang-up.
    pub(crate) fn force_kill(&self) -> Result<(), PtyError> {
        self.signal(rustix::process::Signal::KILL)
    }

    fn signal(&self, signal: rustix::process::Signal) -> Result<(), PtyError> {
        match self.send(signal) {
            // Already gone: that's what we wanted.
            Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(()),
            Err(error) => Err(PtyError::Io(error.to_string())),
        }
    }

    fn send(&self, signal: rustix::process::Signal) -> rustix::io::Result<()> {
        #[cfg(target_os = "linux")]
        if let Some(fd) = &self.fd {
            return rustix::process::pidfd_send_signal(fd, signal);
        }
        let pid = i32::try_from(self.pid)
            .ok()
            .and_then(rustix::process::Pid::from_raw)
            .ok_or(rustix::io::Errno::SRCH)?;
        rustix::process::kill_process(pid, signal)
    }
}

/// Windows support is v2; this only keeps the crate compiling there.
#[cfg(not(unix))]
impl ProcessHandle {
    pub(crate) fn of_child(pid: u32) -> Self {
        Self { pid }
    }

    pub(crate) fn hang_up(&self) -> Result<(), PtyError> {
        Err(PtyError::Io("not supported on this OS yet".into()))
    }

    pub(crate) fn force_kill(&self) -> Result<(), PtyError> {
        self.hang_up()
    }
}

#[cfg(target_os = "linux")]
pub(crate) use linux::{first_member, is_running, members};

#[cfg(not(target_os = "linux"))]
pub(crate) use other::{first_member, is_running, members};

#[cfg(target_os = "linux")]
mod linux {
    use std::os::fd::OwnedFd;

    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::process::{Pid, PidfdFlags, pidfd_open};

    use super::ProcessHandle;

    /// The parts of `/proc/<pid>/stat` we need.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) struct Stat {
        running: bool,
        group: u32,
        session: u32,
        started: u64,
    }

    /// Parse `pid (name) state ppid pgrp session …` (see `man proc_pid_stat`).
    pub(super) fn parse_stat(text: &str) -> Option<Stat> {
        // The name may contain spaces and `)`: the fields start after the last `)`.
        let mut fields = text.rsplit_once(')')?.1.split_whitespace();
        let state = fields.next()?;
        Some(Stat {
            // Z = ended but not reaped, X = dead.
            running: !matches!(state, "Z" | "X"),
            group: fields.nth(1)?.parse().ok()?,
            session: fields.next()?.parse().ok()?,
            // Field 22; the session is field 6.
            started: fields.nth(15)?.parse().ok()?,
        })
    }

    fn stat(pid: u32) -> Option<Stat> {
        parse_stat(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
    }

    pub(super) fn open(pid: u32) -> Option<OwnedFd> {
        let pid = Pid::from_raw(i32::try_from(pid).ok()?)?;
        pidfd_open(pid, PidfdFlags::empty()).ok()
    }

    /// `true` while the process exists and has not ended (a zombie has ended).
    pub(crate) fn is_running(pid: u32) -> bool {
        stat(pid).is_some_and(|stat| stat.running)
    }

    /// Running processes of `group` that belong to the terminal session `session`.
    fn find(group: u32, session: u32) -> Vec<(u32, Stat)> {
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
            .filter_map(|pid| Some((pid, stat(pid)?)))
            .filter(|(_, stat)| stat.belongs_to(group, session))
            .collect()
    }

    impl Stat {
        fn belongs_to(&self, group: u32, session: u32) -> bool {
            self.running && self.group == group && self.session == session
        }
    }

    /// The oldest running process of a group (used when its leader has ended).
    pub(crate) fn first_member(group: u32, session: u32) -> Option<u32> {
        find(group, session)
            .into_iter()
            .min_by_key(|(pid, stat)| (stat.started, *pid))
            .map(|(pid, _)| pid)
    }

    /// Handles for all running processes of a group, safe to signal.
    pub(crate) fn members(group: u32, session: u32) -> Vec<ProcessHandle> {
        find(group, session)
            .into_iter()
            .filter_map(|(pid, _)| {
                let fd = open(pid)?;
                // Look again now that the handle is tied to one process: the id
                // may have changed hands since the first look.
                stat(pid)?
                    .belongs_to(group, session)
                    .then_some(ProcessHandle { pid, fd: Some(fd) })
            })
            .collect()
    }

    impl ProcessHandle {
        /// `false` once the process has ended (or when that can't be known).
        pub(crate) fn is_alive(&self) -> bool {
            let Some(fd) = &self.fd else { return false };
            // A pidfd becomes readable when its process ends.
            let mut fds = [PollFd::new(fd, PollFlags::IN)];
            matches!(poll(&mut fds, Some(&Timespec::default())), Ok(0))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn stat_is_parsed_after_the_last_bracket() {
            let text = "12 (a) b (c) S 1 34 56 0 -1 4 0 0 0 0 0 0 0 0 20 0 1 0 789 0";
            let expected = Stat {
                running: true,
                group: 34,
                session: 56,
                started: 789,
            };
            assert_eq!(parse_stat(text), Some(expected));
            assert!(!parse_stat(&text.replace(" S ", " Z ")).unwrap().running);
            assert_eq!(parse_stat("garbage"), None);
        }

        #[test]
        fn a_group_number_of_another_session_matches_nothing() {
            let me = stat(std::process::id()).unwrap();
            assert!(!members(me.group, me.session).is_empty());
            assert!(members(me.group, me.session + 1).is_empty());
            assert_eq!(first_member(me.group, me.session + 1), None);
        }
    }
}

/// No `/proc`: only the session's own program is known.
#[cfg(not(target_os = "linux"))]
mod other {
    use super::ProcessHandle;

    pub(crate) fn is_running(_pid: u32) -> bool {
        true
    }

    pub(crate) fn first_member(_group: u32, _session: u32) -> Option<u32> {
        None
    }

    pub(crate) fn members(_group: u32, _session: u32) -> Vec<ProcessHandle> {
        Vec::new()
    }

    impl ProcessHandle {
        pub(crate) fn is_alive(&self) -> bool {
            false
        }
    }
}
