//! Text that came from a program in the terminal: untrusted, so it is cleaned
//! before the app shows it outside the terminal.

use crate::limits::AGENT_MESSAGE_MAX_CHARS;

/// Invisible characters that can reorder or hide text (bidi controls, zero-width
/// characters, tags).
fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{061c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

/// One clean line: no control or invisible characters, single spaces, limited
/// length. `None` if nothing is left.
#[must_use]
pub fn clean_line(text: &str) -> Option<String> {
    clean_line_to(text, AGENT_MESSAGE_MAX_CHARS)
}

/// [`clean_line`] with another length limit.
#[must_use]
pub fn clean_line_to(text: &str, max_chars: usize) -> Option<String> {
    let visible: String = text
        .chars()
        .filter(|c| !is_invisible(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let line = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return None;
    }
    if line.chars().count() <= max_chars {
        return Some(line);
    }
    let cut: String = line.chars().take(max_chars.saturating_sub(1)).collect();
    Some(format!("{}…", cut.trim_end()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_untrusted_text() {
        assert_eq!(
            clean_line("Allow\u{1b}[31m \n\t running\u{202e} x?").unwrap(),
            "Allow [31m running x?"
        );
        assert_eq!(clean_line(" \u{200b}\u{7} "), None);
        assert_eq!(clean_line_to("abcdef", 4).unwrap(), "abc…");
        assert_eq!(clean_line_to("abcd", 4).unwrap(), "abcd");
    }
}
