//! Output batching: many small PTY reads → few IPC messages (tech-spec §4).
//!
//! Rule: the first output after a quiet period goes out **at once** (so a typed
//! key echoes with no added delay). While output keeps coming, it is collected and
//! sent at most every `interval`, or as soon as `max_bytes` are waiting.
//!
//! This type is pure logic (no threads, no clock) so it is easy to test; the
//! caller passes the current time.

use std::time::{Duration, Instant};

/// Collects output bytes and decides when to send them.
#[derive(Debug)]
pub struct OutputBatcher {
    interval: Duration,
    max_bytes: usize,
    buffer: Vec<u8>,
    last_sent: Option<Instant>,
}

impl OutputBatcher {
    /// A batcher that sends at most every `interval` or when `max_bytes` wait.
    #[must_use]
    pub fn new(interval: Duration, max_bytes: usize) -> Self {
        Self {
            interval,
            max_bytes,
            buffer: Vec::new(),
            last_sent: None,
        }
    }

    /// Add output read at `now`. Returns a batch to send right away, if any.
    pub fn push(&mut self, data: &[u8], now: Instant) -> Option<Vec<u8>> {
        self.buffer.extend_from_slice(data);
        let quiet = self
            .last_sent
            .is_none_or(|sent| now.duration_since(sent) >= self.interval);
        if quiet || self.buffer.len() >= self.max_bytes {
            self.take(now)
        } else {
            None
        }
    }

    /// When the waiting bytes must be sent, or `None` if nothing is waiting.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        if self.buffer.is_empty() {
            return None;
        }
        // `last_sent` is always set when bytes wait (see `push`), but fall back to
        // "now" instead of panicking if that ever changes.
        Some(
            self.last_sent
                .map_or_else(Instant::now, |sent| sent + self.interval),
        )
    }

    /// Send the waiting bytes if their deadline has passed.
    pub fn poll(&mut self, now: Instant) -> Option<Vec<u8>> {
        match self.deadline() {
            Some(deadline) if now >= deadline => self.take(now),
            _ => None,
        }
    }

    /// Send whatever is waiting, now (used when the session ends).
    pub fn flush(&mut self, now: Instant) -> Option<Vec<u8>> {
        self.take(now)
    }

    fn take(&mut self, now: Instant) -> Option<Vec<u8>> {
        if self.buffer.is_empty() {
            return None;
        }
        self.last_sent = Some(now);
        Some(std::mem::take(&mut self.buffer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTERVAL: Duration = Duration::from_millis(8);
    const MAX: usize = 10;

    fn batcher() -> OutputBatcher {
        OutputBatcher::new(INTERVAL, MAX)
    }

    #[test]
    fn first_output_after_quiet_goes_out_at_once() {
        let mut b = batcher();
        let t0 = Instant::now();
        assert_eq!(b.push(b"a", t0), Some(b"a".to_vec()));
        // Quiet again after the interval → also immediate (keystroke echo).
        assert_eq!(b.push(b"b", t0 + INTERVAL), Some(b"b".to_vec()));
    }

    #[test]
    fn bursts_are_collected_until_the_deadline() {
        let mut b = batcher();
        let t0 = Instant::now();
        b.push(b"a", t0);
        assert_eq!(b.push(b"b", t0 + Duration::from_millis(1)), None);
        assert_eq!(b.push(b"c", t0 + Duration::from_millis(2)), None);
        assert_eq!(b.deadline(), Some(t0 + INTERVAL));
        assert_eq!(b.poll(t0 + Duration::from_millis(7)), None);
        assert_eq!(b.poll(t0 + INTERVAL), Some(b"bc".to_vec()));
        assert_eq!(b.deadline(), None);
    }

    #[test]
    fn full_buffer_goes_out_before_the_deadline() {
        let mut b = batcher();
        let t0 = Instant::now();
        b.push(b"a", t0);
        let t1 = t0 + Duration::from_millis(1);
        assert_eq!(b.push(b"0123456789", t1), Some(b"0123456789".to_vec()));
        // The interval restarts from the forced send.
        assert_eq!(b.push(b"x", t1 + Duration::from_millis(1)), None);
        assert_eq!(b.deadline(), Some(t1 + INTERVAL));
    }

    #[test]
    fn flush_sends_the_rest_and_empty_flush_is_none() {
        let mut b = batcher();
        let t0 = Instant::now();
        b.push(b"a", t0);
        b.push(b"b", t0);
        assert_eq!(b.flush(t0), Some(b"b".to_vec()));
        assert_eq!(b.flush(t0), None);
        assert_eq!(b.poll(t0 + INTERVAL), None);
    }
}
