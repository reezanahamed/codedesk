//! What the threads of a session share.

use std::sync::Arc;
use std::time::Instant;

use core_helper_proto::ProgramExit;
use core_pty::{PtySession, PtySize};

use super::viewer::Viewer;
use crate::ring::Ring;

pub(super) struct State {
    pub(super) terminal: Terminal,
    pub(super) ring: Ring,
    /// The program doesn't wait for anything before this number.
    pub(super) released: u64,
    pub(super) last_output: Instant,
    /// `Kill` was asked: nobody is interested in this session any more.
    pub(super) unwanted: bool,
    pub(super) size: PtySize,
    pub(super) viewer: Option<Viewer>,
    /// Counts the apps that have shown this session.
    pub(super) viewers: u64,
}

pub(super) enum Terminal {
    /// For a moment, while the program starts.
    Starting,
    Running(Arc<dyn PtySession>),
    /// Closed, so that background jobs don't wait for someone who reads their output.
    Ended(ProgramExit, Instant),
}

impl State {
    pub(super) fn running(&self) -> Option<Arc<dyn PtySession>> {
        match &self.terminal {
            Terminal::Running(pty) => Some(Arc::clone(pty)),
            _ => None,
        }
    }

    pub(super) fn exit(&self) -> Option<&ProgramExit> {
        match &self.terminal {
            Terminal::Ended(exit, _) => Some(exit),
            _ => None,
        }
    }

    /// Everything before `seq` is done: the program may print more.
    pub(super) fn release(&mut self, seq: u64) {
        let Some(pty) = self.running() else { return };
        let seq = seq.min(self.ring.end());
        if let Ok(bytes) = usize::try_from(seq.saturating_sub(self.released)) {
            pty.ack(bytes);
            self.released = self.released.max(seq);
        }
    }

    pub(super) fn release_without_viewer(&mut self) {
        if self.viewer.is_none() {
            self.release(self.ring.end());
        }
    }
}
