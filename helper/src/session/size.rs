//! The size of a session's terminal.

use std::sync::Arc;
use std::thread;

use core_common::limits::HELPER_REDRAW_NUDGE;
use core_helper_proto::TerminalSize;
use core_pty::{PtyError, PtySize};

use super::{Session, State};
use crate::connection::Connection;

impl Session {
    /// The terminal in the app of `connection` has a new size.
    pub fn resize(&self, connection: &Connection, size: TerminalSize) -> Result<(), PtyError> {
        let size = checked(size)?;
        let mut state = self.lock();
        if state.is_shown_by(connection) {
            state.set_size(size);
        }
        Ok(())
    }

    /// Makes the program draw everything again: one row less for a moment.
    pub(super) fn nudge(self: &Arc<Self>) {
        let state = self.lock();
        let (cols, rows) = (state.size.cols(), state.size.rows());
        let other = if rows > 1 { rows - 1 } else { rows + 1 };
        let Ok(other) = PtySize::new(cols, other) else {
            return;
        };
        state.tell_size(other);
        drop(state);
        let session = Arc::clone(self);
        let restoring = thread::Builder::new().name("nudge".into()).spawn(move || {
            thread::sleep(HELPER_REDRAW_NUDGE);
            session.restore_size();
        });
        if restoring.is_err() {
            self.restore_size();
        }
    }

    /// The size could have changed since: the newest one counts.
    fn restore_size(&self) {
        let state = self.lock();
        state.tell_size(state.size);
    }
}

impl State {
    pub(super) fn set_size(&mut self, size: PtySize) {
        self.size = size;
        self.tell_size(size);
    }

    fn tell_size(&self, size: PtySize) {
        if let Some(pty) = self.running() {
            // Fails only when the program has ended; its viewer hears that anyway.
            let _ = pty.resize(size);
        }
    }
}

pub(super) fn checked(size: TerminalSize) -> Result<PtySize, PtyError> {
    PtySize::new(size.cols, size.rows)
}
