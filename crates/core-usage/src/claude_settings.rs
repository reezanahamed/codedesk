//! Edits `statusLine` in the text of Claude's `settings.json` without touching any
//! other byte (the user's order, spacing and other settings stay as they are).

use std::collections::HashMap;
use std::ops::Range;

use serde_json::value::RawValue;

use crate::error::UsageError;

const KEY: &str = "statusLine";
const KEY_JSON: &str = "\"statusLine\"";

/// The status line command in the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusLineCommand {
    /// The command itself.
    pub command: String,
    /// The same, exactly as written in the file (with quotes and escapes).
    pub raw: String,
    span: Range<usize>,
}

type Members<'a> = HashMap<String, &'a RawValue>;

fn members(json: &str) -> Result<Members<'_>, UsageError> {
    serde_json::from_str(json).map_err(|_| UsageError::BrokenSettings)
}

/// Where `part` (a piece borrowed from `whole`) is in `whole`.
fn span_in(whole: &str, part: &str) -> Range<usize> {
    let start = part.as_ptr() as usize - whole.as_ptr() as usize;
    start..start + part.len()
}

fn replaced(text: &str, span: &Range<usize>, new: &str) -> String {
    format!("{}{new}{}", &text[..span.start], &text[span.end..])
}

/// The current status line command; `None` when there is no `statusLine`.
///
/// # Errors
/// The text isn't a JSON object, or `statusLine` isn't a command.
pub fn find_command(text: &str) -> Result<Option<StatusLineCommand>, UsageError> {
    let Some(value) = members(text)?.remove(KEY) else {
        return Ok(None);
    };
    let fields = members(value.get()).map_err(|_| UsageError::UnsupportedStatusLine)?;
    let string = |name: &str| {
        let raw = fields.get(name)?.get();
        Some((serde_json::from_str::<String>(raw).ok()?, raw))
    };
    match (string("type"), string("command")) {
        (Some((kind, _)), Some((command, raw))) if kind == "command" => {
            Ok(Some(StatusLineCommand {
                command,
                raw: raw.to_owned(),
                span: span_in(text, raw),
            }))
        }
        _ => Err(UsageError::UnsupportedStatusLine),
    }
}

/// Replaces the command found by [`find_command`] in the same text.
#[must_use]
pub fn replace_command(text: &str, found: &StatusLineCommand, raw: &str) -> String {
    replaced(text, &found.span, raw)
}

/// Adds a `statusLine` to settings that have none. Returns the new text and the
/// piece that was added (for [`remove_status_line`]). Written the way Claude Code
/// itself writes the file, so the piece stays the same when Claude saves settings.
///
/// # Errors
/// The text isn't a JSON object.
pub fn add_status_line(text: &str, raw_command: &str) -> Result<(String, String), UsageError> {
    let end = if members(text)?.is_empty() { "\n" } else { "," };
    let open = text.find('{').ok_or(UsageError::BrokenSettings)? + 1;
    let added = format!(
        "\n  {KEY_JSON}: {{\n    \"type\": \"command\",\n    \"command\": {raw_command}\n  }}{end}"
    );
    Ok((replaced(text, &(open..open), &added), added))
}

/// Takes `statusLine` out again: exactly the `added` piece if it is still there,
/// otherwise the key with its value and one comma.
///
/// # Errors
/// The text isn't a JSON object, or the key is written in an unusual way.
pub fn remove_status_line(text: &str, added: Option<&str>) -> Result<String, UsageError> {
    if let Some(start) = added.and_then(|added| text.find(added)) {
        let span = start..start + added.map_or(0, str::len);
        let result = replaced(text, &span, "");
        // Not valid any more when another setting was added next to it.
        if members(&result).is_ok_and(|left| !left.contains_key(KEY)) {
            return Ok(result);
        }
    }
    let Some(value) = members(text)?.remove(KEY) else {
        return Ok(text.to_owned());
    };
    let value = span_in(text, value.get());
    let before = text[..value.start]
        .trim_end()
        .strip_suffix(':')
        .and_then(|rest| rest.trim_end().strip_suffix(KEY_JSON))
        .ok_or(UsageError::UnsupportedStatusLine)?
        .trim_end();
    let after = &text[value.end..];
    let result = if let Some(rest) = after.trim_start().strip_prefix(',') {
        format!("{before}{rest}")
    } else {
        format!("{}{after}", before.strip_suffix(',').unwrap_or(before))
    };
    members(&result).map_err(|_| UsageError::UnsupportedStatusLine)?;
    Ok(result)
}

/// The settings hold nothing.
#[must_use]
pub fn is_empty(text: &str) -> bool {
    members(text).is_ok_and(|members| members.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS: &str = "\"/data/bin/helper\"";

    #[test]
    fn replacing_and_putting_back_keeps_every_byte() {
        let text = "{ \"model\" : \"opus\",\n\t\"statusLine\":{\"padding\": 2, \"command\":\"echo \\\"hé\\u0020\\\" | cat\",\"type\":\"command\"} ,\"x\":[1, 2]}\n\n";
        let found = find_command(text).unwrap().unwrap();
        assert_eq!(found.command, "echo \"hé \" | cat");
        let connected = replace_command(text, &found, OURS);
        let ours = find_command(&connected).unwrap().unwrap();
        assert_eq!(ours.command, "/data/bin/helper");
        assert!(connected.contains("\"padding\": 2"));
        assert_eq!(replace_command(&connected, &ours, &found.raw), text);
    }

    #[test]
    fn adding_and_removing_keeps_every_byte() {
        for text in [
            "{}",
            "{\n}\n",
            "{\"a\":1}",
            "{\n  \"a\": 1,\n  \"b\": {\"statusLine\": 1}\n}\n",
        ] {
            let (connected, added) = add_status_line(text, OURS).unwrap();
            let found = find_command(&connected).unwrap().unwrap();
            assert_eq!(found.command, "/data/bin/helper");
            assert_eq!(remove_status_line(&connected, Some(&added)).unwrap(), text);
        }
    }

    #[test]
    fn removes_the_key_after_the_file_was_rewritten() {
        for (text, expected) in [
            (
                r#"{"a":1,"statusLine":{"c":"}"},"b":2}"#,
                r#"{"a":1,"b":2}"#,
            ),
            (r#"{"a":1 , "statusLine" : {} }"#, r#"{"a":1  }"#),
            (r#"{"statusLine":{},"b":2}"#, r#"{"b":2}"#),
            (r#"{"statusLine":{}}"#, "{}"),
            (r#"{"b":2}"#, r#"{"b":2}"#),
        ] {
            assert_eq!(remove_status_line(text, Some("gone")).unwrap(), expected);
            assert_eq!(remove_status_line(text, None).unwrap(), expected);
        }
        // Added to an empty file, then Claude saved another setting behind it.
        let (connected, added) = add_status_line("{}", OURS).unwrap();
        let grown = connected.replace("  }\n}", "  },\n  \"model\": \"opus\"\n}");
        let left = remove_status_line(&grown, Some(&added)).unwrap();
        assert_eq!(left, "{\n  \"model\": \"opus\"\n}");
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        for text in ["", "[]", "{\"a\":1,}", "// hi\n{}"] {
            assert!(matches!(
                find_command(text),
                Err(UsageError::BrokenSettings)
            ));
            assert!(add_status_line(text, OURS).is_err());
        }
        for value in ["null", "\"x\"", "{}", r#"{"type":"new","command":"x"}"#] {
            let text = format!("{{\"statusLine\":{value}}}");
            assert!(matches!(
                find_command(&text),
                Err(UsageError::UnsupportedStatusLine)
            ));
        }
        assert!(is_empty(" { } ") && !is_empty("{\"a\":1}") && !is_empty("x"));
    }
}
