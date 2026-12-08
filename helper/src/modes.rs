//! `Modes`: what a program has turned on in the terminal, for output that is gone.
//!
//! Programs switch on things like bracketed paste (`ESC [ ? 2004 h`) or the mouse once,
//! at their start. After hours that output has left the [`crate::ring::Ring`], and an
//! empty terminal that replays the rest would not know about it. So the ring passes
//! everything it forgets through here.

use std::collections::BTreeMap;

use core_common::limits::{HELPER_MODE_PARAMS_MAX_BYTES, HELPER_MODES_MAX};

const ESC: u8 = 0x1b;

/// Modes a terminal starts with: they matter when they are off.
const ON_BY_DEFAULT: [u16; 2] = [7, 25];

#[derive(Debug, Default, Clone)]
enum State {
    #[default]
    Text,
    /// After ESC.
    Escape,
    /// After `ESC [`.
    Bracket,
    /// After `ESC [ ?`, with what followed so far.
    Private(Vec<u8>),
}

/// The private terminal modes (DECSET / DECRST) after all bytes seen so far.
#[derive(Debug, Default, Clone)]
pub struct Modes {
    state: State,
    on: BTreeMap<u16, bool>,
}

impl Modes {
    /// Looks at the next bytes; sequences may be cut anywhere.
    pub fn feed(&mut self, bytes: impl IntoIterator<Item = u8>) {
        for byte in bytes {
            self.state = match (std::mem::take(&mut self.state), byte) {
                (_, ESC) => State::Escape,
                (State::Escape, b'[') => State::Bracket,
                // Full reset.
                (State::Escape, b'c') => {
                    self.on.clear();
                    State::Text
                }
                (State::Bracket, b'?') => State::Private(Vec::new()),
                (State::Private(mut params), b'0'..=b'9' | b';')
                    if params.len() < HELPER_MODE_PARAMS_MAX_BYTES =>
                {
                    params.push(byte);
                    State::Private(params)
                }
                (State::Private(params), b'h' | b'l') => {
                    self.set(&params, byte == b'h');
                    State::Text
                }
                _ => State::Text,
            };
        }
    }

    fn set(&mut self, params: &[u8], on: bool) {
        let params = String::from_utf8_lossy(params);
        for mode in params.split(';').filter_map(|mode| mode.parse().ok()) {
            if on == ON_BY_DEFAULT.contains(&mode) {
                self.on.remove(&mode);
            } else if self.on.len() < HELPER_MODES_MAX {
                self.on.insert(mode, on);
            }
        }
    }

    /// Output that brings a new terminal into the same modes.
    #[must_use]
    pub fn sequences(&self) -> Vec<u8> {
        self.on
            .iter()
            .flat_map(|(mode, on)| {
                let end = if *on { 'h' } else { 'l' };
                format!("\x1b[?{mode}{end}").into_bytes()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(text: &str) -> String {
        let mut modes = Modes::default();
        modes.feed(text.bytes());
        String::from_utf8(modes.sequences()).unwrap()
    }

    #[test]
    fn what_is_on_at_the_end_counts() {
        assert_eq!(after("plain \x1b[31mred\x1b[0m"), "");
        assert_eq!(after("\x1b[?2004hhello"), "\x1b[?2004h");
        assert_eq!(after("\x1b[?2004h\x1b[?2004l"), "");
        assert_eq!(after("\x1b[?1000;1006h"), "\x1b[?1000h\x1b[?1006h");
        assert_eq!(after("\x1b[?1049h\x1bc"), "");
    }

    #[test]
    fn the_cursor_is_on_by_default() {
        assert_eq!(after("\x1b[?25l"), "\x1b[?25l");
        assert_eq!(after("\x1b[?25l\x1b[?25h"), "");
    }

    #[test]
    fn other_and_broken_sequences_change_nothing() {
        assert_eq!(after("\x1b[4h\x1b[?u\x1b[?25$p\x1b[?99999999h"), "");
        assert_eq!(after("\x1b[?20\x1b[?1004h"), "\x1b[?1004h");
        let long = format!("\x1b[?{}h", "1;".repeat(1000));
        assert_eq!(after(&long), "");
    }

    #[test]
    fn sequences_may_come_in_pieces() {
        let mut modes = Modes::default();
        for byte in *b"\x1b[?2004h" {
            modes.feed([byte]);
        }
        assert_eq!(modes.sequences(), b"\x1b[?2004h");
    }
}
