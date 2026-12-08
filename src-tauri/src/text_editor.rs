//! Opens a text file (the settings file) in a text editor. The system's default
//! app for `.json` may be a browser, which shows the file read-only (12.24): then
//! the default app for plain text is used.

use std::path::Path;

/// The settings file's type, and the type every text editor opens.
#[cfg(target_os = "linux")]
const JSON_TYPE: &str = "application/json";
#[cfg(target_os = "linux")]
const TEXT_TYPE: &str = "text/plain";

/// The app to use: the `.json` app if it also edits plain text (a code editor
/// the user chose), else the plain-text app, else the `.json` app after all.
fn pick_editor<T>(json: Option<T>, edits_text: impl Fn(&T) -> bool, text: Option<T>) -> Option<T> {
    match json {
        Some(app) if edits_text(&app) => Some(app),
        json => text.or(json),
    }
}

/// Opens `path` in a text editor (see the module docs).
#[cfg(target_os = "linux")]
pub fn open_text_file(path: &Path) -> Result<(), String> {
    use gio::prelude::AppInfoExt;

    let text_apps = gio::AppInfo::recommended_for_type(TEXT_TYPE);
    let editor = pick_editor(
        gio::AppInfo::default_for_type(JSON_TYPE, false),
        |app| text_apps.iter().any(|text_app| text_app.equal(app)),
        gio::AppInfo::default_for_type(TEXT_TYPE, false),
    );
    match editor {
        Some(app) => app
            .launch(&[gio::File::for_path(path)], None::<&gio::AppLaunchContext>)
            .map_err(|error| error.to_string()),
        None => open_with_default(path),
    }
}

/// Not Linux (v2): the system's default app.
#[cfg(not(target_os = "linux"))]
pub fn open_text_file(path: &Path) -> Result<(), String> {
    open_with_default(path)
}

fn open_with_default(path: &Path) -> Result<(), String> {
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::pick_editor;

    const EDITORS: [&str; 2] = ["code", "gnome-text-editor"];
    fn edits_text(app: &&str) -> bool {
        EDITORS.contains(app)
    }

    #[test]
    fn a_json_app_that_edits_text_is_kept() {
        assert_eq!(
            pick_editor(Some("code"), edits_text, Some("gnome-text-editor")),
            Some("code")
        );
    }

    #[test]
    fn a_browser_for_json_is_replaced_by_the_text_editor() {
        assert_eq!(
            pick_editor(Some("firefox"), edits_text, Some("gnome-text-editor")),
            Some("gnome-text-editor")
        );
    }

    #[test]
    fn without_a_text_editor_the_json_app_is_used() {
        assert_eq!(
            pick_editor(Some("firefox"), edits_text, None),
            Some("firefox")
        );
        assert_eq!(
            pick_editor(None, edits_text, Some("gnome-text-editor")),
            Some("gnome-text-editor")
        );
        assert_eq!(pick_editor::<&str>(None, edits_text, None), None);
    }
}
