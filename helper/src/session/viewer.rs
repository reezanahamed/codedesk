//! The app that shows a session: at most one. What it gets: [`super::sending`].

use std::sync::Arc;
use std::thread;
use std::time::Instant;

use core_common::limits::{HELPER_STALL_TIMEOUT, PTY_FLOW_HIGH_WATERMARK_BYTES};
use core_helper_proto::{AttachFrom, Foreground, ServerMessage, TerminalSize};
use core_pty::PtyError;

use super::{Session, State, size};
use crate::connection::Connection;

/// The app that shows a session.
pub(super) struct Viewer {
    pub(super) number: u64,
    pub(super) connection: Arc<Connection>,
    /// Everything before this number was sent.
    pub(super) next_seq: u64,
    /// Everything before this number was drawn. Also moves during a replay, when the
    /// program doesn't wait for it.
    drawn: u64,
    pub(super) foreground: Option<Foreground>,
    /// Must be told that `foreground` is new.
    pub(super) is_news: bool,
    /// Since when the program waits and nothing was drawn, and `drawn` at that time.
    waiting: Option<(u64, Instant)>,
}

impl Viewer {
    /// `true` when the program is paused and nothing was drawn for too long.
    fn is_stalled(&mut self, is_paused: bool, now: Instant) -> bool {
        match self.waiting {
            _ if !is_paused => self.waiting = None,
            Some((drawn, since)) if drawn == self.drawn => {
                return now.saturating_duration_since(since) >= HELPER_STALL_TIMEOUT;
            }
            _ => self.waiting = Some((self.drawn, now)),
        }
        false
    }
}

impl State {
    pub(super) fn is_shown_by(&self, connection: &Connection) -> bool {
        let viewer = self.viewer.as_ref();
        viewer.is_some_and(|viewer| viewer.connection.is(connection))
    }

    pub(super) fn is_current(&self, number: u64) -> bool {
        let viewer = self.viewer.as_ref();
        viewer.is_some_and(|viewer| viewer.number == number)
    }
}

impl Session {
    /// Shows the session in the app of `connection`; its output follows on a new thread.
    pub fn attach(
        self: &Arc<Self>,
        connection: &Arc<Connection>,
        from: AttachFrom,
        size: TerminalSize,
    ) -> Result<(), PtyError> {
        let size = size::checked(size)?;
        let mut state = self.lock();
        let (seq, prepare, continues) = match from {
            AttachFrom::Seq(seq) if (state.ring.start()..=state.ring.end()).contains(&seq) => {
                (seq, Vec::new(), true)
            }
            _ => {
                let (seq, prepare) = state.ring.replay_start();
                (seq, prepare, false)
            }
        };
        // The old viewer may have been behind.
        state.viewer = None;
        state.release_without_viewer();
        state.viewers += 1;
        let number = state.viewers;
        state.viewer = Some(Viewer {
            number,
            connection: Arc::clone(connection),
            next_seq: seq,
            drawn: seq,
            foreground: None,
            is_news: false,
            waiting: None,
        });
        let end = state.ring.end();
        let resized = state.size != size;
        state.set_size(size);
        drop(state);
        self.changed.notify_all();

        // A program that must draw again: without the output before `seq` the screen can
        // be wrong. A new size does that, too.
        if !continues && !resized {
            self.nudge();
        }
        let session = Arc::clone(self);
        let connection = Arc::clone(connection);
        let first = ServerMessage::Attached {
            session: self.id,
            seq,
            end,
            prepare,
        };
        thread::Builder::new()
            .name("viewer".into())
            .spawn(move || session.serve(&connection, number, first))
            .map_err(|error| {
                self.detach_if(|viewer| viewer.number == number);
                PtyError::Io(error.to_string())
            })?;
        Ok(())
    }

    /// The app of `connection` doesn't show the session any more.
    pub fn detach(&self, connection: &Connection) {
        self.detach_if(|viewer| viewer.connection.is(connection));
    }

    pub(super) fn detach_if(&self, leaves: impl Fn(&Viewer) -> bool) {
        let mut state = self.lock();
        if state.viewer.as_ref().is_some_and(leaves) {
            state.viewer = None;
            state.release_without_viewer();
            drop(state);
            self.changed.notify_all();
        }
    }

    /// Does the app of `connection` show this session? Others must not type.
    pub fn is_shown_by(&self, connection: &Connection) -> bool {
        self.lock().is_shown_by(connection)
    }

    /// The app of `connection` has drawn everything before `seq`.
    pub fn drawn(&self, connection: &Connection, seq: u64) {
        let mut state = self.lock();
        let seq = seq.min(state.ring.end());
        match &mut state.viewer {
            Some(viewer) if viewer.connection.is(connection) => {
                viewer.drawn = viewer.drawn.max(seq);
            }
            _ => return,
        }
        state.release(seq);
    }

    /// Regular look: tells the viewer about a new foreground program, and gives up a
    /// viewer that is gone without a word.
    pub fn check(&self, now: Instant) {
        if self.lock().viewer.is_none() {
            return;
        }
        let foreground = self.foreground();
        let mut state = self.lock();
        let behind = state.ring.end().saturating_sub(state.released);
        // An ended program waits for nobody.
        let is_paused = state.exit().is_none() && behind > PTY_FLOW_HIGH_WATERMARK_BYTES as u64;
        let Some(viewer) = &mut state.viewer else {
            return;
        };
        if viewer.is_stalled(is_paused, now) {
            let connection = Arc::clone(&viewer.connection);
            drop(state);
            connection.close();
            self.detach(&connection);
        } else if foreground.is_some() && viewer.foreground != foreground {
            viewer.foreground = foreground;
            viewer.is_news = true;
            drop(state);
            self.changed.notify_all();
        }
    }
}
