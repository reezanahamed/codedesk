//! OSC 7501, the Program Status Protocol (revision 0.4, 2026-10-10):
//! <https://www.superlogical.com/rex/docs/build/program-status>.
//!
//! `OSC 7501 ; key=value[:key=value…] ST`. Parsing and the records of one
//! terminal; nothing here knows about agents. The support query (`?`) is
//! answered by the renderer, which must keep it in order with other replies.

use std::collections::HashMap;

use base64::Engine;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use core_common::limits::{AGENT_RECORDS_MAX, AGENT_REPORT_MAX_BYTES};

use crate::{AgentState, NeedKind};

/// Limits from the protocol.
const KEY_MAX: usize = 16;
const MSG_MAX_ENCODED: usize = 2732;
const MSG_MAX: usize = 2048;
const TITLE_MAX_ENCODED: usize = 256;
const TITLE_MAX: usize = 192;
const APP_MAX: usize = 32;
const ID_MAX: usize = 128;
const ID_SEGMENT_MAX: usize = 32;
const ID_LEVELS_MAX: usize = 8;

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// A state a program reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportedState {
    /// At rest.
    Idle,
    /// Running.
    Working,
    /// Can't go on until the user acts.
    Blocked,
    /// Finished a piece of work.
    Done,
    /// Failed and stopped.
    Error,
}

/// What a program said about one thing it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Its state.
    pub state: ReportedState,
    /// For [`ReportedState::Blocked`]: how the user can help.
    pub kind: Option<NeedKind>,
    /// Stable program name, e.g. `claude-code`.
    pub app: Option<String>,
    /// One line of text (untrusted).
    pub msg: Option<String>,
}

/// A parsed report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// Replace the record `id` (`""` = the root record).
    Set {
        /// `/`-separated path.
        id: String,
        /// The new record.
        record: Record,
    },
    /// Remove the record `id` and everything below it.
    Clear {
        /// `/`-separated path; `""` = everything.
        id: String,
    },
}

/// Parses the text after `7501;`. `None`: not a valid report (ignored whole).
#[must_use]
pub fn parse_report(payload: &str) -> Option<Report> {
    if payload.len() > AGENT_REPORT_MAX_BYTES {
        return None;
    }
    let mut values: HashMap<&str, &str> = HashMap::new();
    for pair in payload.split(':') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if key.len() > KEY_MAX {
            return None;
        }
        let valid = !key.is_empty()
            && key.bytes().all(|b| b.is_ascii_lowercase())
            && value.bytes().all(is_value_byte);
        if valid {
            values.insert(key, value);
        }
    }

    // Text is checked first: a bad one discards the whole report.
    let msg = decode_text(values.get("msg"), MSG_MAX_ENCODED, MSG_MAX)?;
    decode_text(values.get("title"), TITLE_MAX_ENCODED, TITLE_MAX)?;
    let id = match values.get("id") {
        None => String::new(),
        Some(id) if is_valid_id(id) => (*id).to_owned(),
        Some(_) => return None,
    };
    let state = match *values.get("state")? {
        "idle" => ReportedState::Idle,
        "working" => ReportedState::Working,
        "blocked" => ReportedState::Blocked,
        "done" => ReportedState::Done,
        "error" => ReportedState::Error,
        "clear" => return Some(Report::Clear { id }),
        _ => return None,
    };
    let kind = match values.get("kind").copied() {
        Some("permission") => Some(NeedKind::Permission),
        Some("question") => Some(NeedKind::Question),
        Some("auth") => Some(NeedKind::Auth),
        _ => None,
    };
    let app = values
        .get("app")
        .filter(|app| is_name(app, APP_MAX))
        .map(|app| (*app).to_owned());
    Some(Report::Set {
        id,
        record: Record {
            state,
            kind: kind.filter(|_| state == ReportedState::Blocked),
            app,
            msg,
        },
    })
}

fn is_value_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"_.,+/=-".contains(&b)
}

/// `[A-Za-z0-9_.+-]{1,max}`
fn is_name(text: &str, max: usize) -> bool {
    (1..=max).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
}

fn is_valid_id(id: &str) -> bool {
    id.len() <= ID_MAX
        && id.split('/').count() <= ID_LEVELS_MAX
        && id
            .split('/')
            .all(|segment| is_name(segment, ID_SEGMENT_MAX))
}

/// Outer `None` = invalid; inner `None` = not there or empty.
#[allow(clippy::option_option)]
fn decode_text(encoded: Option<&&str>, max_encoded: usize, max: usize) -> Option<Option<String>> {
    let Some(encoded) = encoded.filter(|text| !text.is_empty()) else {
        return Some(None);
    };
    if encoded.len() > max_encoded {
        return None;
    }
    let text = String::from_utf8(BASE64.decode(encoded).ok()?).ok()?;
    // `is_control` is exactly U+0000–1F and U+007F–9F.
    (text.len() <= max && !text.chars().any(char::is_control)).then_some(Some(text))
}

/// What all records of a terminal say together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary<'a> {
    /// The state to show.
    pub state: AgentState,
    /// Help needed, for [`AgentState::Needs`].
    pub kind: Option<NeedKind>,
    /// Text of the record that decided.
    pub msg: Option<&'a str>,
}

/// The records of one terminal.
#[derive(Debug, Default)]
pub struct Records {
    /// Record and the order number of its last update.
    records: HashMap<String, (u64, Record)>,
    updates: u64,
}

impl Records {
    /// Apply a report.
    pub fn apply(&mut self, report: Report) {
        match report {
            Report::Set { id, record } => {
                self.updates += 1;
                self.records.insert(id, (self.updates, record));
                if self.records.len() > AGENT_RECORDS_MAX
                    && let Some(oldest) = self
                        .records
                        .iter()
                        .min_by_key(|(_, (update, _))| *update)
                        .map(|(id, _)| id.clone())
                {
                    self.records.remove(&oldest);
                }
            }
            Report::Clear { id } if id.is_empty() => self.clear(),
            Report::Clear { id } => {
                let below = format!("{id}/");
                self.records
                    .retain(|other, _| *other != id && !other.starts_with(&below));
            }
        }
    }

    /// Forget everything (terminal reset, the program ended).
    pub fn clear(&mut self) {
        self.records.clear();
    }

    /// A shell prompt started: nothing runs any more; results stay.
    pub fn prompt_started(&mut self) {
        self.records.retain(|_, (_, record)| {
            matches!(record.state, ReportedState::Done | ReportedState::Error)
        });
    }

    /// No records.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Something is being worked on, even if something else is blocked.
    #[must_use]
    pub fn any_working(&self) -> bool {
        self.records
            .values()
            .any(|(_, record)| record.state == ReportedState::Working)
    }

    /// The program's name: the root record's, else the newest record's that has one.
    #[must_use]
    pub fn app(&self) -> Option<&str> {
        let root = self.records.get("").and_then(|(_, r)| r.app.as_deref());
        root.or_else(|| {
            self.records
                .values()
                .filter_map(|(update, r)| Some((update, r.app.as_deref()?)))
                .max_by_key(|(update, _)| **update)
                .map(|(_, app)| app)
        })
    }

    /// The most important state of all records; the newest record of that state
    /// gives the text. `None` without records.
    #[must_use]
    pub fn summary(&self) -> Option<Summary<'_>> {
        let rank = |state| match state {
            ReportedState::Blocked => 4,
            ReportedState::Working => 3,
            ReportedState::Error => 2,
            ReportedState::Done => 1,
            ReportedState::Idle => 0,
        };
        let (_, record) = self
            .records
            .values()
            .max_by_key(|(update, record)| (rank(record.state), *update))?;
        Some(Summary {
            state: match record.state {
                ReportedState::Blocked => AgentState::Needs,
                ReportedState::Working => AgentState::Working,
                ReportedState::Error => AgentState::Error,
                ReportedState::Done => AgentState::Done,
                ReportedState::Idle => AgentState::Idle,
            },
            kind: record.kind,
            msg: record.msg.as_deref(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(payload: &str) -> (String, Record) {
        match parse_report(payload) {
            Some(Report::Set { id, record }) => (id, record),
            other => panic!("{payload:?} gave {other:?}"),
        }
    }

    fn records(payloads: &[&str]) -> Records {
        let mut records = Records::default();
        for payload in payloads {
            records.apply(parse_report(payload).unwrap());
        }
        records
    }

    #[test]
    fn parses_what_claude_and_codex_really_send() {
        // Captured from claude 2.1.334 (trust dialog) and codex 0.171.0.
        let (id, record) =
            set("state=blocked:app=claude-code:kind=permission:msg=dHJ1c3QgdGhpcyBmb2xkZXI=");
        assert_eq!(id, "");
        assert_eq!(record.state, ReportedState::Blocked);
        assert_eq!(record.kind, Some(NeedKind::Permission));
        assert_eq!(record.app.as_deref(), Some("claude-code"));
        assert_eq!(record.msg.as_deref(), Some("trust this folder"));

        let (_, record) = set("state=working:app=codex");
        assert_eq!(record.state, ReportedState::Working);
        assert_eq!(
            parse_report("state=clear"),
            Some(Report::Clear { id: String::new() })
        );
    }

    #[test]
    fn skips_bad_pairs_and_unknown_keys() {
        let (_, record) = set("x: =1:BAD=1:new=1:state=idle:state = working :msg=SGk:app=a b");
        assert_eq!(record.state, ReportedState::Working, "last value wins");
        assert_eq!(record.msg.as_deref(), Some("Hi"), "padding is optional");
        assert_eq!(record.app, None);
        let (_, record) = set("state=working:kind=auth");
        assert_eq!(record.kind, None, "kind only counts when blocked");
        let (_, record) = set("state=blocked:kind=coffee");
        assert_eq!(record.kind, None);
    }

    #[test]
    fn discards_whole_reports() {
        let long_msg = format!("state=working:msg={}", "A".repeat(MSG_MAX_ENCODED + 4));
        let long = format!("state=working:x={}", "a".repeat(AGENT_REPORT_MAX_BYTES));
        for payload in [
            "",
            "?",
            "msg=SGk=",
            "state=sleeping",
            "state=working:id=",
            "state=working:id=a//b",
            "state=working:id=a/b/c/d/e/f/g/h/i",
            "state=working:msg=A",
            "state=working:msg=G1szMW0=", // ESC [31m
            "state=working:title=Cg==",   // newline
            "state=working:aaaaaaaaaaaaaaaaa=1",
            &long_msg,
            &long,
        ] {
            assert_eq!(parse_report(payload), None, "{payload:.60}");
        }
    }

    #[test]
    fn newest_record_of_the_most_important_state_wins() {
        let mut all = records(&[
            "state=working:app=codex",
            "state=blocked:id=startup/trust:kind=permission:msg=YQ==",
            "state=blocked:id=startup/hooks:kind=question:msg=Yg==",
            "state=done:id=other",
        ]);
        let summary = all.summary().unwrap();
        assert_eq!(summary.state, AgentState::Needs);
        assert_eq!(summary.kind, Some(NeedKind::Question));
        assert_eq!(summary.msg, Some("b"));
        assert_eq!(all.app(), Some("codex"));
        assert!(all.any_working());

        all.apply(parse_report("state=clear:id=startup").unwrap());
        assert_eq!(all.summary().unwrap().state, AgentState::Working);
        all.prompt_started();
        assert_eq!(all.summary().unwrap().state, AgentState::Done);
        all.apply(parse_report("state=clear").unwrap());
        assert!(all.summary().is_none());
    }

    #[test]
    fn a_report_replaces_its_record_completely() {
        let all = records(&["state=blocked:kind=auth:msg=YQ==", "state=blocked"]);
        let summary = all.summary().unwrap();
        assert_eq!((summary.kind, summary.msg), (None, None));
    }

    #[test]
    fn drops_the_oldest_record_past_the_limit() {
        let mut all = Records::default();
        for i in 0..=AGENT_RECORDS_MAX {
            all.apply(parse_report(&format!("state=idle:id=r{i}")).unwrap());
        }
        assert_eq!(all.records.len(), AGENT_RECORDS_MAX);
        assert!(!all.records.contains_key("r0"));
    }
}
