//! Counts work that must finish before the app quits.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

/// Running work. Clones count together.
#[derive(Debug, Clone, Default)]
pub struct PendingWork(Arc<(Mutex<usize>, Condvar)>);

/// Work is running until this is dropped.
#[derive(Debug)]
pub struct WorkGuard(PendingWork);

impl PendingWork {
    /// Some work starts.
    #[must_use]
    pub fn start(&self) -> WorkGuard {
        self.change(|count| count + 1);
        WorkGuard(self.clone())
    }

    /// Waits until nothing is running. `false`: still running after `timeout`.
    pub fn wait(&self, timeout: Duration) -> bool {
        let (count, changed) = &*self.0;
        let count = count.lock().unwrap_or_else(PoisonError::into_inner);
        let (count, _) = changed
            .wait_timeout_while(count, timeout, |count| *count > 0)
            .unwrap_or_else(PoisonError::into_inner);
        *count == 0
    }

    fn change(&self, change: impl FnOnce(usize) -> usize) {
        let (count, changed) = &*self.0;
        let mut count = count.lock().unwrap_or_else(PoisonError::into_inner);
        *count = change(*count);
        changed.notify_all();
    }
}

impl Drop for WorkGuard {
    fn drop(&mut self) {
        self.0.change(|count| count.saturating_sub(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_running_work_but_not_forever() {
        let work = PendingWork::default();
        assert!(work.wait(Duration::ZERO));
        let guard = work.start();
        assert!(!work.wait(Duration::from_millis(20)));
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            drop(guard);
        });
        assert!(work.wait(Duration::from_secs(5)));
        thread.join().unwrap();
    }
}
