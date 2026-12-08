//! Runs `git status` for one folder in the background, never twice at once:
//! requests that come in while it runs are merged into one more run.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;

use crate::error::GitError;
use crate::local::GitStatusProvider;
use crate::status::GitStatus;

/// Receives each new status (on the refresher's thread).
pub type StatusCallback = Box<dyn FnMut(Result<GitStatus, GitError>) + Send + 'static>;

#[derive(Debug, Default)]
struct Flags {
    requested: bool,
    stopped: bool,
}

/// Background git status for one folder. Dropping it stops the thread after the
/// current run (it is not joined: a slow git must not block the caller).
#[derive(Debug)]
pub struct GitRefresher {
    shared: Arc<(Mutex<Flags>, Condvar)>,
}

impl GitRefresher {
    /// Starts the worker thread. Nothing runs until [`GitRefresher::request`].
    ///
    /// # Errors
    /// The OS couldn't start a thread.
    pub fn start(
        provider: Arc<dyn GitStatusProvider>,
        dir: PathBuf,
        mut on_status: StatusCallback,
    ) -> Result<Self, std::io::Error> {
        let shared = Arc::new((Mutex::new(Flags::default()), Condvar::new()));
        let worker = Arc::clone(&shared);
        thread::Builder::new()
            .name("git-status".into())
            .spawn(move || {
                let (lock, wake) = &*worker;
                loop {
                    {
                        let mut flags = lock.lock().unwrap_or_else(PoisonError::into_inner);
                        while !flags.requested && !flags.stopped {
                            flags = wake.wait(flags).unwrap_or_else(PoisonError::into_inner);
                        }
                        if flags.stopped {
                            return;
                        }
                        flags.requested = false;
                    }
                    on_status(provider.status(&dir));
                }
            })?;
        Ok(Self { shared })
    }

    /// Asks for a fresh status. Cheap; many calls during one run cause one more run.
    pub fn request(&self) {
        let (lock, wake) = &*self.shared;
        lock.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .requested = true;
        wake.notify_one();
    }
}

impl Drop for GitRefresher {
    fn drop(&mut self) {
        let (lock, wake) = &*self.shared;
        lock.lock().unwrap_or_else(PoisonError::into_inner).stopped = true;
        wake.notify_one();
    }
}
