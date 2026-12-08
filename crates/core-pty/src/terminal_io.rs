//! Reading from and writing to the app's side of a terminal (the PTY "master").
//!
//! Not portable-pty's own reader and writer: its writer types Enter and Ctrl+D
//! into the terminal when it is dropped (which can answer a question of a program
//! that is still running), and its reader can't be stopped while it waits.
//! Here both stop as soon as [`HangUp::close`] is called.

use std::io::{Read, Write};

use portable_pty::MasterPty;

use crate::error::PtyError;

/// Both directions of a terminal, and the switch that stops them.
pub(crate) struct TerminalIo {
    pub(crate) reader: Box<dyn Read + Send>,
    pub(crate) writer: Box<dyn Write + Send>,
    pub(crate) hang_up: HangUp,
}

#[cfg(unix)]
pub(crate) use unix::HangUp;

#[cfg(not(unix))]
pub(crate) use other::HangUp;

impl TerminalIo {
    #[cfg(unix)]
    pub(crate) fn open(master: &dyn MasterPty) -> Result<Self, PtyError> {
        unix::open(master).map_err(|error| PtyError::Spawn(error.to_string()))
    }

    #[cfg(not(unix))]
    pub(crate) fn open(master: &dyn MasterPty) -> Result<Self, PtyError> {
        let spawn_error = |error: &dyn std::fmt::Display| PtyError::Spawn(error.to_string());
        Ok(Self {
            reader: master.try_clone_reader().map_err(|e| spawn_error(&e))?,
            writer: master.take_writer().map_err(|e| spawn_error(&e))?,
            hang_up: HangUp,
        })
    }
}

#[cfg(unix)]
mod unix {
    use std::fs::File;
    use std::io::{self, ErrorKind, PipeReader, PipeWriter, Read, Write};
    use std::sync::{Mutex, PoisonError};

    use filedescriptor::FileDescriptor;
    use portable_pty::MasterPty;
    use rustix::event::{PollFd, PollFlags, poll};

    use super::TerminalIo;

    /// Stops the reader and writer: they wait for the other end of this pipe too.
    pub(crate) struct HangUp(Mutex<Option<PipeWriter>>);

    impl HangUp {
        /// Reader and writer stop now and release the terminal.
        pub(crate) fn close(&self) {
            self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        }
    }

    pub(super) fn open(master: &dyn MasterPty) -> io::Result<TerminalIo> {
        let fd = master
            .as_raw_fd()
            .ok_or_else(|| io::Error::other("the terminal has no file descriptor"))?;
        let mut fd = FileDescriptor::dup(&fd).map_err(io::Error::other)?;
        // Waiting happens in `poll`, so it can be interrupted.
        fd.set_non_blocking(true).map_err(io::Error::other)?;
        let (closed, keep_open) = io::pipe()?;
        let end = |closed| -> io::Result<_> {
            Ok(TerminalEnd {
                file: fd.as_file().map_err(io::Error::other)?,
                closed,
            })
        };
        Ok(TerminalIo {
            reader: Box::new(end(closed.try_clone()?)?),
            writer: Box::new(end(closed)?),
            hang_up: HangUp(Mutex::new(Some(keep_open))),
        })
    }

    struct TerminalEnd {
        file: File,
        closed: PipeReader,
    }

    impl TerminalEnd {
        /// Wait until the terminal is ready for `wanted` (or has ended).
        /// `None` after [`HangUp::close`].
        fn wait(&self, wanted: PollFlags) -> io::Result<Option<PollFlags>> {
            let mut fds = [
                PollFd::new(&self.file, wanted),
                PollFd::new(&self.closed, PollFlags::IN),
            ];
            poll(&mut fds, None)?;
            Ok(fds[1].revents().is_empty().then(|| fds[0].revents()))
        }
    }

    impl Read for TerminalEnd {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            while self.wait(PollFlags::IN)?.is_some() {
                match self.file.read(buffer) {
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                    result => return result,
                }
            }
            Ok(0)
        }
    }

    impl Write for TerminalEnd {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            while let Some(ready) = self.wait(PollFlags::OUT)? {
                match self.file.write(data) {
                    // No room, and nobody left who could make room.
                    Err(error)
                        if error.kind() == ErrorKind::WouldBlock
                            && !ready.contains(PollFlags::HUP) => {}
                    result => return result,
                }
            }
            Err(ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
}

/// Windows support is v2; this only keeps the crate compiling there.
#[cfg(not(unix))]
mod other {
    pub(crate) struct HangUp;

    impl HangUp {
        pub(crate) fn close(&self) {}
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::io::Read;
    use std::sync::mpsc;
    use std::time::Duration;

    use portable_pty::{PtySize, native_pty_system};

    use super::*;

    /// A quiet background job can keep the terminal open after the shell has ended.
    #[test]
    fn close_stops_a_reader_that_waits_for_output() {
        // `pair` stays open, so there is neither output nor an end.
        let pair = native_pty_system().openpty(PtySize::default()).unwrap();
        let mut io = TerminalIo::open(pair.master.as_ref()).unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(io.reader.read(&mut [0; 8]).unwrap()));
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
        io.hang_up.close();
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), 0);
    }
}
