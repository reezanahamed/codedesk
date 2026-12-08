//! `aterm-helper attach`: started through SSH, connects the app with the daemon. It
//! understands nothing of what it passes on.

use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Instant;

use core_common::limits::{
    HELPER_CHUNK_BYTES, HELPER_START_POLL, HELPER_START_RETRY, HELPER_START_TIMEOUT,
};
use core_helper_proto::MAGIC;

use crate::DAEMON;
use crate::error::{Context, HelperError};
use crate::paths::Paths;

/// Runs until the app or the daemon hangs up.
pub fn run() -> Result<(), HelperError> {
    let (socket, first) = connect(&Paths::prepare()?)?;
    let mut from_daemon = socket.try_clone().context("couldn't use the socket")?;
    let mut to_daemon = socket;
    // Not joined: it can wait for ever for an app that has nothing to say.
    thread::spawn(move || {
        // An error means the same as the end: somebody is gone.
        let _ = copy(&mut io::stdin().lock(), &mut to_daemon);
        let _ = to_daemon.shutdown(Shutdown::Both);
    });
    // The same here.
    let mut output = io::stdout().lock();
    let _ = output
        .write_all(&first)
        .and_then(|()| output.flush())
        .and_then(|()| copy(&mut from_daemon, &mut output));
    Ok(())
}

/// Like `io::copy`, but nothing waits in a buffer.
fn copy(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let mut buffer = vec![0; HELPER_CHUNK_BYTES];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(read) => {
                to.write_all(&buffer[..read])?;
                to.flush()?;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

/// Connects to the daemon; starts it if it isn't there. Also returns its first bytes: a
/// daemon that is just ending can take the connection, but says nothing.
fn connect(paths: &Paths) -> Result<(UnixStream, Vec<u8>), HelperError> {
    let begin = Instant::now();
    let mut started: Option<Instant> = None;
    loop {
        let error = match UnixStream::connect(&paths.socket).and_then(greeted) {
            Ok(connected) => return Ok(connected),
            Err(error) => error,
        };
        if begin.elapsed() >= HELPER_START_TIMEOUT {
            return Err(error).context("the helper's daemon doesn't start");
        }
        // Again after a while: the one we saw starting can have met one that was ending.
        if started.is_none_or(|at| at.elapsed() >= HELPER_START_RETRY) {
            start_daemon()?;
            started = Some(Instant::now());
        }
        thread::sleep(HELPER_START_POLL);
    }
}

fn greeted(mut socket: UnixStream) -> io::Result<(UnixStream, Vec<u8>)> {
    let mut first = vec![0; MAGIC.len()];
    socket.set_read_timeout(Some(HELPER_START_TIMEOUT))?;
    socket.read_exact(&mut first)?;
    socket.set_read_timeout(None)?;
    Ok((socket, first))
}

fn start_daemon() -> Result<(), HelperError> {
    let program = std::env::current_exe().context("couldn't find the helper")?;
    // Without our input and output: else the SSH server would wait for the daemon.
    let mut daemon = Command::new(program)
        .arg(DAEMON)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("couldn't start the helper's daemon")?;
    // It can end at once, if another one is running.
    thread::spawn(move || daemon.wait());
    Ok(())
}
