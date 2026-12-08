//! `Ticker`: a background thread that does something at a fixed interval.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Set to `true` to stop the thread; the condvar wakes it right away.
type StopSignal = Arc<(Mutex<bool>, Condvar)>;

/// Runs until [`Ticker::stop`] is called or it is dropped.
#[derive(Debug)]
pub struct Ticker {
    stop: StopSignal,
    thread: Option<JoinHandle<()>>,
}

impl Ticker {
    /// Call `tick` now and then again every `interval`, on a thread named `name`.
    ///
    /// # Errors
    /// The thread couldn't start.
    pub fn start(
        name: &str,
        interval: Duration,
        mut tick: impl FnMut() + Send + 'static,
    ) -> std::io::Result<Self> {
        let stop: StopSignal = Arc::new((Mutex::new(false), Condvar::new()));
        let thread_stop = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                loop {
                    tick();
                    let (lock, wake) = &*thread_stop;
                    let stopped = lock.lock().unwrap_or_else(PoisonError::into_inner);
                    let (stopped, _) = wake
                        .wait_timeout_while(stopped, interval, |stopped| !*stopped)
                        .unwrap_or_else(PoisonError::into_inner);
                    if *stopped {
                        break;
                    }
                }
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }

    /// Stop the thread and wait for it to end.
    pub fn stop(&mut self) {
        let (lock, wake) = &*self.stop;
        *lock.lock().unwrap_or_else(PoisonError::into_inner) = true;
        wake.notify_all();
        if let Some(thread) = self.thread.take() {
            // A panicked tick thread has already printed its message.
            let _ = thread.join();
        }
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn ticks_until_stopped() {
        let (sender, receiver) = mpsc::channel();
        let mut ticker = Ticker::start("test-ticker", Duration::from_millis(1), move || {
            let _ = sender.send(());
        })
        .unwrap();
        for _ in 0..3 {
            receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        ticker.stop();
        while receiver.try_recv().is_ok() {}
        // The thread (and its sender) is gone.
        assert_eq!(receiver.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }
}
