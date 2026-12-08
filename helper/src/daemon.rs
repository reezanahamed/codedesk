//! `aterm-helper daemon`: owns the terminals. Started by `attach`; ends by itself when
//! there is nothing to keep alive.

use std::io::ErrorKind;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use core_common::Ticker;
use core_common::limits::{HELPER_ACCEPT_RETRY, HELPER_IDLE_CHECK, PTY_FOREGROUND_POLL_INTERVAL};
use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::connection;
use crate::error::{Context, HelperError};
use crate::paths::Paths;
use crate::place::{self, Place};
use crate::sessions::Sessions;

/// Runs until there was nothing to do for `idle_exit`.
pub fn run(idle_exit: Duration) -> Result<(), HelperError> {
    // Away from the SSH session: its end must not reach us. Fails only for the leader
    // of a process group, i.e. when started by hand.
    let _ = rustix::process::setsid();
    let Some(mut place) = Place::take(Paths::prepare()?)? else {
        return Ok(());
    };
    // Don't keep a disk busy that somebody wants to unmount.
    std::env::set_current_dir("/").context("couldn't change the folder")?;

    let mut apps = Apps::default();
    let checked = Arc::clone(&apps.sessions);
    let _ticker = Ticker::start("check", PTY_FOREGROUND_POLL_INTERVAL, move || {
        checked.check(Instant::now());
    })
    .context("couldn't start a thread")?;

    let mut last_needed = Instant::now();
    loop {
        if let Some(socket) = next_app(place.listener())? {
            apps.serve(socket);
        }
        let needed = apps.are_here() || !apps.sessions.is_empty();
        if needed {
            last_needed = Instant::now();
        }
        if !place.is_ours() {
            if !needed {
                return Ok(());
            }
            // Deleted while terminals are running: nobody could reach them. If another
            // daemon was quicker, we get the place when it ends. Errors (a full disk)
            // can pass: the terminals must live on.
            if let Ok(Some(again)) = Paths::prepare().and_then(Place::take) {
                place = again;
            }
        } else if !needed && last_needed.elapsed() >= idle_exit {
            let quicker = place.close()?;
            if quicker.is_empty() {
                return Ok(());
            }
            quicker.into_iter().for_each(|socket| apps.serve(socket));
            // The next round opens the socket again.
        } else if !place.is_reachable() {
            let _ = place.listen_again();
        }
    }
}

/// The apps that are connected, and what they share.
#[derive(Default)]
struct Apps {
    sessions: Arc<Sessions>,
    /// Every connection has a copy.
    here: Arc<()>,
    /// Number of the last connection.
    last: u64,
}

impl Apps {
    fn are_here(&self) -> bool {
        Arc::strong_count(&self.here) > 1
    }

    fn serve(&mut self, socket: UnixStream) {
        self.last += 1;
        let number = self.last;
        let (sessions, here) = (Arc::clone(&self.sessions), Arc::clone(&self.here));
        // Without a thread the socket is dropped, and the app sees that nobody answers.
        let _ = thread::Builder::new().name("app".into()).spawn(move || {
            let _here = here;
            // However it ended, the app is gone and can't be told.
            let _ = connection::serve(number, socket, &sessions);
        });
    }
}

/// Waits a moment for an app.
fn next_app(listener: &UnixListener) -> Result<Option<UnixStream>, HelperError> {
    let wait = Timespec::try_from(HELPER_IDLE_CHECK).ok();
    let mut waiting = [PollFd::new(listener, PollFlags::IN)];
    match poll(&mut waiting, wait.as_ref()) {
        Ok(0) | Err(rustix::io::Errno::INTR) => return Ok(None),
        Ok(_) => {}
        Err(error) => return Err(error).context("couldn't wait for apps"),
    }
    match place::accept(listener) {
        Ok(socket) => return Ok(Some(socket)),
        Err(error) if is_passing(error.kind()) => {}
        // For example too many open files: the sessions must live on.
        Err(_) => thread::sleep(HELPER_ACCEPT_RETRY),
    }
    Ok(None)
}

fn is_passing(error: ErrorKind) -> bool {
    matches!(
        error,
        ErrorKind::WouldBlock | ErrorKind::Interrupted | ErrorKind::ConnectionAborted
    )
}
