//! System notifications ("claude needs you" while the window is in the
//! background). Sent from Rust, so the webview gets no notification permission.

use core_common::SessionId;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::{ActionPerformed, NotificationExt};

use crate::error::AppError;
use crate::events::{AGENT_OPEN_EVENT, AgentOpenPayload};

/// Key of the session id in a notification's extra data.
const SESSION_KEY: &str = "sessionId";

/// The plugin's action id for a click on the notification itself.
const TAP_ACTION: &str = "tap";

/// The main window's label (`tauri.conf.json`).
const MAIN_WINDOW: &str = "main";

/// Shows a notification about a session.
pub fn show(
    app: &AppHandle,
    session_id: SessionId,
    title: &str,
    body: &str,
) -> Result<(), AppError> {
    app.notification()
        .builder()
        .title(title)
        // Some desktops read the text as simple markup.
        .body(escape_markup(body))
        .extra(SESSION_KEY, session_id.to_string())
        .show()
        .map_err(|error| AppError::internal(error.to_string()))
}

/// The text comes from a program in the terminal: no tags, no entities.
fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A click on a notification brings the window to the front and tells the UI
/// which tab to show.
pub fn listen_for_clicks(app: &AppHandle) -> Result<(), AppError> {
    let handle = app.clone();
    app.notification()
        .on_action(move |action| {
            if let Some(session_id) = clicked_session(action) {
                open(&handle, session_id);
            }
        })
        .map_err(|error| AppError::internal(error.to_string()))
}

fn clicked_session(action: &ActionPerformed) -> Option<SessionId> {
    if action.action_id() != TAP_ACTION {
        return None;
    }
    let extra = action.notification()?.extra();
    extra.get(SESSION_KEY)?.as_str()?.parse().ok()
}

fn open(app: &AppHandle, session_id: SessionId) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let shown = window
            .unminimize()
            .and_then(|()| window.show())
            .and_then(|()| window.set_focus());
        if let Err(error) = shown {
            tracing::warn!(%error, "couldn't bring the window to the front");
        }
    }
    if let Err(error) = app.emit(AGENT_OPEN_EVENT, AgentOpenPayload { session_id }) {
        tracing::debug!(%error, "couldn't send agent://open");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(id: &str, session: &str) -> ActionPerformed {
        serde_json::from_value(serde_json::json!({
            "actionId": id,
            "notification": { "id": 1, "title": "x", "extra": { "sessionId": session } },
        }))
        .unwrap()
    }

    #[test]
    fn a_click_gives_the_session() {
        let session = SessionId::new();
        assert_eq!(
            clicked_session(&action("tap", &session.to_string())),
            Some(session)
        );
        assert_eq!(
            clicked_session(&action("dismiss", &session.to_string())),
            None
        );
        assert_eq!(clicked_session(&action("tap", "nope")), None);
    }

    #[test]
    fn escapes_markup() {
        assert_eq!(
            escape_markup("<b>run</b> a && b"),
            "&lt;b&gt;run&lt;/b&gt; a &amp;&amp; b"
        );
    }
}
