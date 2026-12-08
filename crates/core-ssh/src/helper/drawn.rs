//! The window counts drawn bytes, the helper wants the number of the last drawn one.
//! They differ: some drawn bytes are our own, and lost output has numbers, too.

use std::collections::VecDeque;

#[derive(Debug, Default)]
pub(super) struct Drawn {
    sent: u64,
    drawn: u64,
    /// After how many sent bytes which number is reached.
    pieces: VecDeque<(u64, u64)>,
}

impl Drawn {
    /// `bytes` go to the window; when they are drawn, everything before `seq` is done.
    pub(super) fn sent(&mut self, bytes: usize, seq: u64) {
        self.sent += bytes as u64;
        self.pieces.push_back((self.sent, seq));
    }

    /// The window has drawn `bytes` more. Gives the number that is new for the helper.
    pub(super) fn ack(&mut self, bytes: usize) -> Option<u64> {
        self.drawn = self.sent.min(self.drawn + bytes as u64);
        let mut seq = None;
        while let Some((end, reached)) = self.pieces.front().copied()
            && end <= self.drawn
        {
            seq = Some(reached);
            self.pieces.pop_front();
        }
        seq
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_whole_pieces_and_skips_our_own_bytes() {
        let mut drawn = Drawn::default();
        drawn.sent(10, 10);
        // Lost output: 3 bytes of our own, then it goes on at 500.
        drawn.sent(3, 500);
        drawn.sent(20, 520);
        assert_eq!(drawn.ack(9), None);
        assert_eq!(drawn.ack(1), Some(10));
        assert_eq!(drawn.ack(4), Some(500));
        assert_eq!(drawn.ack(1000), Some(520));
        assert_eq!(drawn.ack(1), None);
    }
}
