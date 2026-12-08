//! The background loops of a session (see `local.rs` for the overview). Server
//! terminals (`core-ssh`) use [`pump`] too.

use std::io::{ErrorKind, Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Instant;

use core_common::limits::{
    PTY_EXIT_DRAIN_TIMEOUT, PTY_OUTPUT_BATCH_INTERVAL, PTY_OUTPUT_BATCH_MAX_BYTES,
    PTY_READ_BUFFER_BYTES,
};

use crate::backend::{OutputSink, SessionCallbacks};
use crate::batcher::OutputBatcher;
use crate::flow::FlowControl;
use crate::types::ExitInfo;

/// Exit code reported when the program's real status could not be read.
pub const UNKNOWN_EXIT_CODE: u32 = 1;

/// What the reader and waiter threads tell the pump thread.
pub enum Event {
    /// Output.
    Data(Vec<u8>),
    /// No more output will come.
    Eof,
    /// The program has ended.
    Exited(ExitInfo),
    /// The session is being closed: don't report the end before `Closed`, so
    /// that programs can finish (and the app doesn't quit before they are gone).
    Closing,
    /// Closing is finished.
    Closed,
    /// Run this between the output before it and the output after it.
    Between(Box<dyn FnOnce() + Send>),
}

pub(crate) fn read_loop(
    mut reader: Box<dyn Read + Send>,
    flow: &FlowControl,
    events: &Sender<Event>,
) {
    let mut buffer = vec![0_u8; PTY_READ_BUFFER_BYTES];
    while flow.wait_for_room() {
        match reader.read(&mut buffer) {
            // Linux returns EIO (an error) instead of 0 once the program is gone.
            Ok(0) => break,
            Ok(read) => {
                flow.sent(read);
                if events.send(Event::Data(buffer[..read].to_vec())).is_err() {
                    break;
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    let _ = events.send(Event::Eof);
}

pub(crate) fn write_loop(mut writer: Box<dyn Write + Send>, input: &Receiver<Vec<u8>>) {
    for data in input {
        if let Err(error) = writer.write_all(&data).and_then(|()| writer.flush()) {
            tracing::debug!(%error, "terminal input write failed; session is ending");
            break;
        }
    }
}

/// Batch output, then report the exit once output has ended (or after a short
/// wait, because a background job can keep the terminal open after the shell
/// has exited). `release` runs before the exit is reported: it stops the other
/// threads.
pub fn pump(events: &Receiver<Event>, callbacks: SessionCallbacks, release: impl FnOnce()) {
    let SessionCallbacks { on_output, on_exit } = callbacks;
    let send = |batch: Option<Vec<u8>>, sink: &OutputSink| {
        if let Some(batch) = batch {
            sink(batch);
        }
    };
    let mut batcher = OutputBatcher::new(PTY_OUTPUT_BATCH_INTERVAL, PTY_OUTPUT_BATCH_MAX_BYTES);
    let mut exit: Option<ExitInfo> = None;
    let mut exit_deadline: Option<Instant> = None;
    let mut eof = false;
    let mut closing = false;

    while closing || !(eof && exit.is_some()) {
        let wake_at = match (batcher.deadline(), exit_deadline) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let event = match wake_at {
            Some(at) => match events.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(event) => Some(event),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match events.recv() {
                Ok(event) => Some(event),
                Err(_) => break,
            },
        };
        let now = Instant::now();
        match event {
            Some(Event::Data(data)) => send(batcher.push(&data, now), &on_output),
            Some(Event::Eof) => eof = true,
            Some(Event::Exited(info)) => {
                exit = Some(info);
                exit_deadline = (!closing).then(|| now + PTY_EXIT_DRAIN_TIMEOUT);
            }
            Some(Event::Closing) => {
                closing = true;
                exit_deadline = None;
            }
            Some(Event::Closed) => {
                closing = false;
                exit_deadline = exit.is_some().then(|| now + PTY_EXIT_DRAIN_TIMEOUT);
            }
            Some(Event::Between(work)) => {
                send(batcher.flush(now), &on_output);
                work();
            }
            None => {}
        }
        send(batcher.poll(now), &on_output);
        if exit_deadline.is_some_and(|deadline| now >= deadline) {
            break;
        }
    }

    send(batcher.flush(Instant::now()), &on_output);
    release();
    let info = exit.unwrap_or(ExitInfo {
        code: UNKNOWN_EXIT_CODE,
        signal: None,
        lost: false,
        moved: false,
    });
    tracing::info!(code = info.code, signal = ?info.signal, "terminal session ended");
    on_exit(info);
}
