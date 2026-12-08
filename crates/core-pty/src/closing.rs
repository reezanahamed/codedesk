//! The second half of closing a session: give its programs time to end, then
//! force the ones that are left.
//!
//! Only two things are ever signalled: the session's own program and what runs in
//! its terminal's foreground. Background jobs are left to the shell, as in any
//! terminal, so `nohup`, `disown` and `setsid` keep working.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

use core_common::limits::{PTY_KILL_GRACE, PTY_KILL_POLL_INTERVAL};

use crate::processes::{ProcessHandle, members};

/// The foreground process group when the closing started.
pub(crate) struct ForegroundGroup {
    group: u32,
    session: u32,
    members: Vec<ProcessHandle>,
}

impl ForegroundGroup {
    /// `None` when the session's own program is in front: its group may also hold
    /// background programs started by `.bashrc`, which must survive.
    pub(crate) fn find(group: Option<u32>, session: u32) -> Option<Self> {
        let group = group.filter(|group| *group != session)?;
        Some(Self {
            group,
            session,
            members: members(group, session),
        })
    }

    pub(crate) fn hang_up(&self) {
        for member in &self.members {
            // E.g. `sudo`: not ours to signal; the kernel hangs it up with the terminal.
            if let Err(error) = member.hang_up() {
                tracing::debug!(%error, "couldn't hang up a foreground program");
            }
        }
    }

    fn is_alive(&self) -> bool {
        self.members.iter().any(ProcessHandle::is_alive)
    }

    fn force_kill(&self) {
        // As long as one known member lives, the numbers of its group and session
        // can't belong to anyone else. Without one, look no further.
        if !self.is_alive() {
            return;
        }
        // Look again: programs may have started helpers since.
        for member in members(self.group, self.session) {
            if let Err(error) = member.force_kill() {
                tracing::warn!(%error, "couldn't force a foreground program to end");
            }
        }
    }
}

/// Wait until everything has ended, at most [`PTY_KILL_GRACE`], then use force.
pub(crate) fn finish(
    program: &ProcessHandle,
    exited: &Arc<AtomicBool>,
    foreground: Option<&ForegroundGroup>,
) {
    let deadline = Instant::now() + PTY_KILL_GRACE;
    let has_exited = || exited.load(Ordering::SeqCst);
    while !has_exited() || foreground.is_some_and(ForegroundGroup::is_alive) {
        if Instant::now() >= deadline {
            if let Some(foreground) = foreground {
                foreground.force_kill();
            }
            if !has_exited()
                && let Err(error) = program.force_kill()
            {
                tracing::warn!(%error, "force kill failed");
            }
            return;
        }
        thread::sleep(PTY_KILL_POLL_INTERVAL);
    }
}
