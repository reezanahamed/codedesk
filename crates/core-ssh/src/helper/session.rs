//! `Session`: one terminal of the helper, as the app sees it.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use core_common::SessionId;
use core_common::limits::{HELPER_CHUNK_BYTES, HELPER_KILL_WAIT};
use core_helper_proto::{AttachFrom, ClientMessage, Foreground, ServerMessage, TerminalSize};
use core_pty::{
    Event, ExitInfo, ForegroundProcess, PtyError, PtySession, PtySize, UNKNOWN_EXIT_CODE,
};
use tokio::runtime::Handle;

use super::drawn::Drawn;
use super::link::Link;
use super::pty::ReplaySink;
use crate::remote_pty::ended;

/// Full reset (RIS): output is missing, so what is on the screen is wrong.
const CLEAR: &[u8] = b"\x1bc";

pub(super) struct Session {
    pub(super) id: SessionId,
    link: Weak<Link>,
    runtime: Handle,
    events: Sender<Event>,
    on_replay: ReplaySink,
    /// Never locked while the link gets locked.
    state: Mutex<State>,
}

struct State {
    size: PtySize,
    /// The program was started here just now: its first output is no replay.
    is_new: bool,
    /// Until the first `Attached`.
    is_empty: bool,
    /// `Attach` was asked: what comes before the answer is old.
    attaching: bool,
    /// Number of the next byte.
    next_seq: u64,
    /// Output before this number is a replay.
    replay_end: Option<u64>,
    drawn: Drawn,
    foreground: Option<Foreground>,
    /// Who waits for the program to start or to be attached.
    waiting: Option<Sender<Result<(), PtyError>>>,
    over: bool,
}

/// What the owner has to do after a message.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum After {
    Nothing,
    /// Forget the session, also on the server if `on_server`.
    Forget {
        on_server: bool,
    },
}

impl Session {
    pub(super) fn new(
        id: SessionId,
        link: &Arc<Link>,
        runtime: Handle,
        size: PtySize,
        is_new: bool,
        events: Sender<Event>,
        on_replay: ReplaySink,
    ) -> Self {
        Self {
            id,
            link: Arc::downgrade(link),
            runtime,
            events,
            on_replay,
            state: Mutex::new(State {
                size,
                is_new,
                is_empty: true,
                attaching: false,
                next_seq: 0,
                replay_end: None,
                drawn: Drawn::default(),
                foreground: None,
                waiting: None,
                over: false,
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Every change is a few plain assignments.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn send(&self, message: &ClientMessage) -> bool {
        let link = self.link.upgrade();
        link.is_some_and(|link| link.send(message))
    }

    /// The next answer about this session goes to `waiting`.
    pub(super) fn wait_with(&self, waiting: Sender<Result<(), PtyError>>) {
        self.lock().waiting = Some(waiting);
    }

    /// `false`: nobody waited.
    pub(super) fn answer(&self, answer: Result<(), PtyError>) -> bool {
        let waiting = self.lock().waiting.take();
        // It can have given up.
        waiting.is_some_and(|waiting| waiting.send(answer).is_ok())
    }

    /// The request that shows this session here, from where we are.
    pub(super) fn attach_message(&self) -> ClientMessage {
        let mut state = self.lock();
        state.attaching = true;
        ClientMessage::Attach {
            session: self.id,
            from: if state.is_empty {
                AttachFrom::Start
            } else {
                AttachFrom::Seq(state.next_seq)
            },
            size: wire(state.size),
        }
    }

    pub(super) fn is_attaching(&self) -> bool {
        self.lock().attaching
    }

    /// Is it waiting for its start? Then it has nothing to come back to.
    pub(super) fn is_waiting(&self) -> bool {
        self.lock().waiting.is_some()
    }

    pub(super) fn handle(&self, message: ServerMessage) -> After {
        match message {
            ServerMessage::Attached {
                seq, end, prepare, ..
            } => self.attached(seq, end, prepare),
            ServerMessage::Output { seq, data, .. } => self.output(seq, data),
            ServerMessage::ProcessInfo { foreground, .. } => self.lock().foreground = foreground,
            ServerMessage::Exit { exit, .. } if !self.is_attaching() => {
                self.finish(ExitInfo {
                    signal: exit.signal,
                    ..ended(exit.code, None)
                });
                return After::Forget { on_server: true };
            }
            ServerMessage::Detached { .. } if !self.is_attaching() => {
                self.finish(ExitInfo {
                    moved: true,
                    ..ended(UNKNOWN_EXIT_CODE, None)
                });
                return After::Forget { on_server: false };
            }
            _ => {}
        }
        After::Nothing
    }

    fn attached(&self, seq: u64, end: u64, prepare: Vec<u8>) {
        let mut state = self.lock();
        state.attaching = false;
        let mut text = Vec::new();
        if !state.is_empty && seq != state.next_seq {
            text.extend_from_slice(CLEAR);
        }
        text.extend(prepare);
        let replays = end > seq && !(state.is_empty && state.is_new);
        self.set_replay(&mut state, replays.then_some(end));
        state.is_empty = false;
        state.next_seq = seq;
        self.draw(&mut state, text);
        drop(state);
        self.answer(Ok(()));
    }

    fn output(&self, seq: u64, mut data: Vec<u8>) {
        let mut state = self.lock();
        if state.attaching {
            return;
        }
        let end = seq + data.len() as u64;
        if let Some(replay_end) = state.replay_end
            && end >= replay_end
        {
            // At most the length of `data`.
            let old = usize::try_from(replay_end.saturating_sub(seq)).unwrap_or(data.len());
            let new = data.split_off(old);
            state.next_seq = replay_end.max(seq);
            self.draw(&mut state, data);
            self.set_replay(&mut state, None);
            data = new;
        }
        state.next_seq = end;
        self.draw(&mut state, data);
    }

    fn draw(&self, state: &mut State, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            state.drawn.sent(bytes.len(), state.next_seq);
            // The pump is gone only after the end.
            let _ = self.events.send(Event::Data(bytes));
        }
    }

    fn set_replay(&self, state: &mut State, end: Option<u64>) {
        if state.replay_end.is_some() != end.is_some() {
            let (tell, replays) = (Arc::clone(&self.on_replay), end.is_some());
            let tell = Box::new(move || tell(replays));
            let _ = self.events.send(Event::Between(tell));
        }
        state.replay_end = end;
    }

    /// The end for the app, whatever happens on the server.
    pub(super) fn finish(&self, exit: ExitInfo) {
        if !std::mem::replace(&mut self.lock().over, true) {
            let _ = self.events.send(Event::Eof);
            let _ = self.events.send(Event::Exited(exit));
        }
    }

    /// Like `finish`, and the link forgets it.
    fn leave(&self, exit: ExitInfo) {
        if let Some(link) = self.link.upgrade() {
            link.forget(self.id);
        }
        self.finish(exit);
    }
}

/// What [`super::pty::HelperPty`] gives to the app.
pub(super) struct Shown(pub(super) Arc<Session>);

impl PtySession for Shown {
    /// Without a connection there is nobody to type to.
    fn write(&self, data: Vec<u8>) -> Result<(), PtyError> {
        let session = self.0.id;
        for part in data.chunks(HELPER_CHUNK_BYTES) {
            let data = part.to_vec();
            self.0.send(&ClientMessage::Input { session, data });
        }
        Ok(())
    }

    fn resize(&self, size: PtySize) -> Result<(), PtyError> {
        self.0.lock().size = size;
        let (session, size) = (self.0.id, wire(size));
        // Without a connection: attaching tells the size.
        self.0.send(&ClientMessage::Resize { session, size });
        Ok(())
    }

    fn ack(&self, bytes: usize) {
        let seq = self.0.lock().drawn.ack(bytes);
        if let Some(seq) = seq {
            let session = self.0.id;
            self.0.send(&ClientMessage::Ack { session, seq });
        }
    }

    /// The end of the program is told by the server, if there is a connection.
    fn kill(&self) -> Result<(), PtyError> {
        let session = Arc::clone(&self.0);
        let exit = ended(UNKNOWN_EXIT_CODE, None);
        // After `detach` this must not end the program.
        if session.lock().over {
            return Ok(());
        }
        if session.send(&ClientMessage::Kill {
            session: session.id,
        }) {
            self.0.runtime.spawn(async move {
                tokio::time::sleep(HELPER_KILL_WAIT).await;
                session.leave(exit);
            });
        } else {
            session.leave(exit);
        }
        Ok(())
    }

    fn detach(&self) -> Result<(), PtyError> {
        self.0.send(&ClientMessage::Detach { session: self.0.id });
        self.0.leave(ended(0, None));
        Ok(())
    }

    fn quit(&self) -> Result<(), PtyError> {
        let only_shell = self.foreground().is_some_and(|program| program.is_shell);
        if only_shell {
            self.kill()
        } else {
            self.detach()
        }
    }

    fn pid(&self) -> Option<u32> {
        None
    }

    fn foreground(&self) -> Option<ForegroundProcess> {
        let foreground = self.0.lock().foreground.clone()?;
        Some(ForegroundProcess {
            pid: None,
            name: foreground.name,
            is_shell: foreground.is_shell,
        })
    }
}

pub(super) fn wire(size: PtySize) -> TerminalSize {
    TerminalSize {
        cols: size.cols(),
        rows: size.rows(),
    }
}
