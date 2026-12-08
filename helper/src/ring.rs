//! `Ring`: the last output of a session. Every byte has a number: the first one a
//! program prints is 0.

use std::collections::VecDeque;

use core_common::limits::HELPER_LINE_START_SEARCH_BYTES;

use crate::modes::Modes;

/// See the module docs.
#[derive(Debug)]
pub struct Ring {
    bytes: VecDeque<u8>,
    capacity: usize,
    /// Number of the next byte.
    end: u64,
    /// The terminal modes at the first byte still here.
    modes: Modes,
}

impl Ring {
    /// Keeps the last `capacity` bytes, for a slow app up to twice as many.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            bytes: VecDeque::new(),
            capacity,
            end: 0,
            modes: Modes::default(),
        }
    }

    /// Adds new output and forgets the oldest, but nothing from number `needed` on: that
    /// still has to be sent. (Too much of it is forgotten all the same.)
    pub fn push(&mut self, data: &[u8], needed: Option<u64>) {
        self.end += data.len() as u64;
        self.bytes.extend(data);
        let over = |capacity: usize| self.bytes.len().saturating_sub(capacity);
        let sent = needed.map_or(self.bytes.len(), |seq| {
            self.index(seq.clamp(self.start(), self.end))
        });
        let forget = over(self.capacity).min(sent).max(over(2 * self.capacity));
        self.modes.feed(self.bytes.drain(..forget));
    }

    /// Number of the oldest byte still here.
    #[must_use]
    pub fn start(&self) -> u64 {
        self.end - self.bytes.len() as u64
    }

    /// Number of the next byte the program will print.
    #[must_use]
    pub fn end(&self) -> u64 {
        self.end
    }

    /// At most `max` bytes from number `from` on, and the number of the first one: later
    /// than `from` if that is gone.
    #[must_use]
    pub fn read(&self, from: u64, max: usize) -> (u64, Vec<u8>) {
        let from = from.clamp(self.start(), self.end);
        let bytes = self.bytes.range(self.index(from)..);
        (from, bytes.take(max).copied().collect())
    }

    /// Where an empty terminal should start, and what it has to draw first.
    #[must_use]
    pub fn replay_start(&self) -> (u64, Vec<u8>) {
        let start = self.start();
        if start == 0 {
            return (0, Vec::new());
        }
        let mut beginning = self.bytes.iter().take(HELPER_LINE_START_SEARCH_BYTES);
        let skipped = beginning
            .position(|byte| *byte == b'\n')
            .map_or(0, |n| n + 1);
        // Modes switched in the skipped part count, too.
        let mut modes = self.modes.clone();
        modes.feed(self.bytes.iter().take(skipped).copied());
        (start + skipped as u64, modes.sequences())
    }

    fn index(&self, seq: u64) -> usize {
        // `seq` is between start and end, so this is at most `bytes.len()`.
        usize::try_from(seq - self.start()).unwrap_or(self.bytes.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(capacity: usize, parts: &[&str]) -> Ring {
        let mut ring = Ring::new(capacity);
        for part in parts {
            ring.push(part.as_bytes(), None);
        }
        ring
    }

    #[test]
    fn keeps_the_newest_bytes_and_their_numbers() {
        let ring = filled(5, &["abc", "def", "g"]);
        assert_eq!((ring.start(), ring.end()), (2, 7));
        assert_eq!(ring.read(0, 100), (2, b"cdefg".to_vec()));
        assert_eq!(ring.read(4, 2), (4, b"ef".to_vec()));
        assert_eq!(ring.read(7, 100), (7, Vec::new()));
        assert_eq!(ring.read(99, 100), (7, Vec::new()));
    }

    #[test]
    fn what_must_still_be_sent_is_kept_up_to_a_limit() {
        let mut ring = filled(4, &["abcd"]);
        ring.push(b"ef", Some(1));
        assert_eq!(ring.read(0, 100), (1, b"bcdef".to_vec()));
        ring.push(b"ghijkl", Some(1));
        assert_eq!(ring.read(0, 100), (4, b"efghijkl".to_vec()));
        ring.push(b"m", None);
        assert_eq!(ring.read(0, 100), (9, b"jklm".to_vec()));
    }

    #[test]
    fn one_push_can_be_bigger_than_everything() {
        let ring = filled(3, &["ab", "cdefgh"]);
        assert_eq!(ring.read(0, 100), (5, b"fgh".to_vec()));
    }

    #[test]
    fn nothing_lost_is_replayed_from_the_first_byte() {
        let ring = filled(100, &["$ \x1b[?2004h\nls"]);
        assert_eq!(ring.replay_start(), (0, Vec::new()));
    }

    #[test]
    fn a_cut_replay_starts_at_a_line_with_the_right_modes() {
        // Lost: the paste mode. Skipped with the cut line: the hidden cursor.
        let ring = filled(19, &["\x1b[?2004h", "xx\x1b[?25l 1;31m\r\nline"]);
        let (seq, prepare) = ring.replay_start();
        assert_eq!(ring.read(seq, 100).1, b"line");
        assert_eq!(prepare, b"\x1b[?25l\x1b[?2004h");
    }

    #[test]
    fn a_mode_turned_off_in_the_skipped_line_stays_off() {
        let ring = filled(13, &["\x1b[?2004h", "\x1b[?2004l\nline"]);
        assert_eq!(ring.replay_start(), (17, Vec::new()));
    }

    #[test]
    fn a_replay_without_lines_starts_where_it_can() {
        let ring = filled(4, &["abcdef"]);
        assert_eq!(ring.replay_start(), (2, Vec::new()));
    }
}
