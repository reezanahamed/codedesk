//! The thread of a viewer: sends it everything it must see, in order.

use std::sync::PoisonError;

use core_common::limits::HELPER_CHUNK_BYTES;
use core_helper_proto::ServerMessage;

use super::{Session, State, millis};
use crate::connection::Connection;

/// What a viewer gets next.
enum Next {
    Message(ServerMessage),
    /// Nothing follows after this one.
    Last(ServerMessage),
    Gone,
}

impl Session {
    /// Sends everything the viewer `number` must see.
    pub(super) fn serve(&self, connection: &Connection, number: u64, first: ServerMessage) {
        // Checked when it is our turn to send: the same app can have attached again while
        // we waited, and must not get old messages after the new "attached".
        let is_current = || self.lock().is_current(number);
        let mut sent = connection.send_if(&first, is_current);
        while sent {
            sent = match self.next(connection, number) {
                Next::Message(message) => connection.send_if(&message, is_current),
                Next::Last(message @ ServerMessage::Detached { .. }) => {
                    connection.send_if(&message, || !self.lock().is_shown_by(connection));
                    false
                }
                Next::Last(message) => {
                    connection.send_if(&message, is_current);
                    false
                }
                Next::Gone => false,
            };
        }
        self.detach_if(|viewer| viewer.number == number);
    }

    /// Waits until there is something to send. Everything before was sent.
    fn next(&self, connection: &Connection, number: u64) -> Next {
        let session = self.id;
        let mut state = self
            .changed
            .wait_while(self.lock(), |state| {
                state.viewer.as_ref().is_some_and(|viewer| {
                    viewer.number == number
                        && !viewer.is_news
                        && viewer.next_seq >= state.ring.end()
                }) && state.exit().is_none()
            })
            .unwrap_or_else(PoisonError::into_inner);
        let State {
            viewer,
            ring,
            last_output,
            ..
        } = &mut *state;
        let viewer = match viewer {
            Some(viewer) if viewer.number == number => viewer,
            // The same app attached again: it must not hear "detached" after that.
            Some(viewer) if !viewer.connection.is(connection) => {
                return Next::Last(ServerMessage::Detached { session });
            }
            _ => return Next::Gone,
        };
        if std::mem::take(&mut viewer.is_news) {
            return Next::Message(ServerMessage::ProcessInfo {
                session,
                foreground: viewer.foreground.clone(),
                quiet_ms: millis(last_output.elapsed()),
            });
        }
        if viewer.next_seq < ring.start() {
            // The output it needs is gone, although the ring waits for it up to a limit: a
            // program that prints a lot while it is being closed. It starts again here.
            let (seq, prepare) = ring.replay_start();
            viewer.next_seq = seq;
            return Next::Message(ServerMessage::Attached {
                session,
                seq,
                end: ring.end(),
                prepare,
            });
        }
        if viewer.next_seq < ring.end() {
            let (seq, data) = ring.read(viewer.next_seq, HELPER_CHUNK_BYTES);
            viewer.next_seq = seq + data.len() as u64;
            return Next::Message(ServerMessage::Output { session, seq, data });
        }
        match state.exit() {
            Some(exit) => Next::Last(ServerMessage::Exit {
                session,
                exit: exit.clone(),
            }),
            // Not possible: something has ended the waiting.
            None => Next::Gone,
        }
    }
}
