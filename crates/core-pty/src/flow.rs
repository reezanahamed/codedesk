//! Flow control: pause reading the PTY while the UI is behind.
//!
//! Every byte sent to the UI counts as "in flight" until the UI says it has drawn
//! it ([`FlowControl::ack`]). When too much is in flight the reader thread waits.
//! The program then blocks on its own writes, like in any real terminal, and
//! `Ctrl+C` reaches it right away instead of after megabytes of old output.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

#[derive(Debug, Default)]
struct State {
    in_flight: usize,
    draining: bool,
    closed: bool,
}

/// Shared counter of unacknowledged output bytes.
#[derive(Debug)]
pub struct FlowControl {
    high_watermark: usize,
    state: Mutex<State>,
    changed: Condvar,
}

impl FlowControl {
    /// Reading pauses while more than `high_watermark` bytes are in flight.
    #[must_use]
    pub fn new(high_watermark: usize) -> Self {
        Self {
            high_watermark,
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
        }
    }

    /// Count `bytes` as sent to the UI.
    pub fn sent(&self, bytes: usize) {
        self.lock().in_flight += bytes;
    }

    /// The UI has drawn `bytes`. Wakes the reader if it was waiting.
    pub fn ack(&self, bytes: usize) {
        let mut state = self.lock();
        state.in_flight = state.in_flight.saturating_sub(bytes);
        self.changed.notify_all();
    }

    /// Read on without waiting for the UI: the program is being closed and must be
    /// able to print its last output, or it blocks and can't clean up.
    pub fn drain(&self) {
        self.lock().draining = true;
        self.changed.notify_all();
    }

    /// Stop all waiting for good (the session is ending).
    pub fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_all();
    }

    /// Block until reading may continue. Returns `false` once closed.
    pub fn wait_for_room(&self) -> bool {
        let state = self.lock();
        let state = self
            .changed
            .wait_while(state, |s| {
                !s.closed && !s.draining && s.in_flight > self.high_watermark
            })
            .unwrap_or_else(PoisonError::into_inner);
        !state.closed
    }

    /// Bytes currently in flight (for tests and logs).
    #[must_use]
    pub fn in_flight(&self) -> usize {
        self.lock().in_flight
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A panic while holding this tiny lock can't leave the counter half
        // updated, so a poisoned lock is still safe to use.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    const WAIT: Duration = Duration::from_millis(50);

    #[test]
    fn counts_and_acks() {
        let flow = FlowControl::new(10);
        flow.sent(8);
        flow.sent(4);
        assert_eq!(flow.in_flight(), 12);
        flow.ack(5);
        assert_eq!(flow.in_flight(), 7);
        flow.ack(100);
        assert_eq!(flow.in_flight(), 0);
    }

    #[test]
    fn has_room_below_the_watermark() {
        let flow = FlowControl::new(10);
        flow.sent(10);
        assert!(flow.wait_for_room());
    }

    #[test]
    fn waits_above_the_watermark_until_ack() {
        let flow = Arc::new(FlowControl::new(10));
        flow.sent(11);
        let (tx, rx) = mpsc::channel();
        let waiter = Arc::clone(&flow);
        thread::spawn(move || tx.send(waiter.wait_for_room()).unwrap());
        assert!(rx.recv_timeout(WAIT).is_err(), "should still be waiting");
        flow.ack(5);
        assert!(rx.recv_timeout(Duration::from_secs(2)).unwrap());
    }

    #[test]
    fn drain_reads_on_until_closed() {
        let flow = FlowControl::new(1);
        flow.sent(5);
        flow.drain();
        assert!(flow.wait_for_room());
        flow.close();
        assert!(!flow.wait_for_room());
    }

    #[test]
    fn close_wakes_the_waiter_with_false() {
        let flow = Arc::new(FlowControl::new(1));
        flow.sent(5);
        let (tx, rx) = mpsc::channel();
        let waiter = Arc::clone(&flow);
        thread::spawn(move || tx.send(waiter.wait_for_room()).unwrap());
        assert!(rx.recv_timeout(WAIT).is_err());
        flow.close();
        assert!(!rx.recv_timeout(Duration::from_secs(2)).unwrap());
    }
}
