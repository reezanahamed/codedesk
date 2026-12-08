//! What the Select controls of the Settings page offer: the monospace fonts
//! and the shells installed on this computer.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use core_common::limits::{FONT_LIST_MAX_BYTES, FONT_LIST_TIMEOUT};
use core_common::run_limited;
use serde::Serialize;

use super::{FONT_FAMILY_DEFAULT, valid_font_family, valid_shell};

/// The list of login shells of the system.
pub const ETC_SHELLS: &str = "/etc/shells";

/// Everything the Select controls offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsChoices {
    /// See [`monospace_fonts`].
    pub fonts: Vec<String>,
    /// See [`installed_shells`].
    pub shells: Vec<ShellChoice>,
    /// The user's login shell (`$SHELL`), used when `defaultShell` is empty.
    pub login_shell: Option<String>,
}

/// Looks at fonts, shells and `$SHELL`. Runs `fc-list`: not on the main thread.
#[must_use]
pub fn settings_choices() -> SettingsChoices {
    SettingsChoices {
        fonts: monospace_fonts(),
        shells: installed_shells(),
        login_shell: std::env::var("SHELL")
            .ok()
            .filter(|shell| !shell.is_empty()),
    }
}

/// Fonts that say they are monospace but are not for text.
const NOT_TEXT_FONTS: &[&str] = &["Emoji", "SignWriting"];

/// The bundled font first, then the installed monospace fonts by name. Without
/// `fc-list` (or if it fails) only the bundled font.
#[must_use]
pub fn monospace_fonts() -> Vec<String> {
    let mut command = Command::new("fc-list");
    command.args([":spacing=mono", "family"]);
    let listed = match run_limited(&mut command, FONT_LIST_TIMEOUT, FONT_LIST_MAX_BYTES) {
        Ok(output) if output.success => String::from_utf8_lossy(&output.stdout).into_owned(),
        Ok(output) => {
            tracing::debug!(error = %output.error_line, "fc-list failed");
            String::new()
        }
        Err(error) => {
            tracing::debug!(%error, "fc-list didn't run");
            String::new()
        }
    };
    font_names(&listed)
}

/// `fc-list` prints one family per line, translated names after a comma.
/// Names the setting would refuse are left out, so every choice works.
fn font_names(listed: &str) -> Vec<String> {
    let installed: BTreeSet<&str> = listed
        .lines()
        .filter_map(|line| line.split(',').next())
        .map(str::trim)
        .filter(|name| *name != FONT_FAMILY_DEFAULT && valid_font_family(name))
        .filter(|name| !NOT_TEXT_FONTS.iter().any(|word| name.contains(word)))
        .collect();
    std::iter::once(FONT_FAMILY_DEFAULT)
        .chain(installed)
        .map(str::to_owned)
        .collect()
}

/// One shell for Settings → Shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShellChoice {
    /// The program name, e.g. `zsh`.
    pub name: String,
    /// As `/etc/shells` lists it.
    pub path: String,
}

/// The shells of `/etc/shells` that exist, one per program: links to the same
/// program (`/bin/bash` and `/usr/bin/bash`) count once, the first one listed.
#[must_use]
pub fn installed_shells() -> Vec<ShellChoice> {
    let text = std::fs::read_to_string(ETC_SHELLS).unwrap_or_default();
    shell_choices(&text, |path| std::fs::canonicalize(path).ok())
}

fn shell_choices(
    text: &str,
    resolve: impl Fn(&Path) -> Option<std::path::PathBuf>,
) -> Vec<ShellChoice> {
    let mut seen = BTreeSet::new();
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && valid_shell(line))
        .filter_map(|line| {
            let real = resolve(Path::new(line))?;
            if !seen.insert(real) {
                return None;
            }
            let name = Path::new(line).file_name()?.to_string_lossy().into_owned();
            Some(ShellChoice {
                name,
                path: line.to_owned(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn fonts_bundled_first_then_sorted_without_duplicates() {
        let listed = "Ubuntu Mono\nDejaVu Sans Mono\nNoto Color Emoji\n\
            Noto Sans SignWriting,Noto Sans SignWrit\nJetBrains Mono\n\
            Source Code Pro,Source Code Pro Semibold\nDejaVu Sans Mono\nBad\"Font\n\n";
        assert_eq!(
            font_names(listed),
            [
                "JetBrains Mono",
                "DejaVu Sans Mono",
                "Source Code Pro",
                "Ubuntu Mono"
            ]
        );
        assert_eq!(font_names(""), ["JetBrains Mono"]);
    }

    #[test]
    fn shells_exist_once_per_program() {
        let text = "# /etc/shells: valid login shells\n/bin/sh\n/usr/bin/sh\n/bin/bash\n\
            /usr/bin/bash\n/bin/rbash\n/usr/bin/fish\n/opt/gone/zsh\nrelative/sh\n";
        let resolve = |path: &Path| -> Option<PathBuf> {
            let real = match path.to_str()? {
                "/bin/sh" | "/usr/bin/sh" => "/usr/bin/dash",
                "/bin/bash" | "/usr/bin/bash" | "/bin/rbash" => "/usr/bin/bash",
                "/usr/bin/fish" => "/usr/bin/fish",
                _ => return None,
            };
            Some(PathBuf::from(real))
        };
        let names: Vec<_> = shell_choices(text, resolve)
            .into_iter()
            .map(|choice| (choice.name, choice.path))
            .collect();
        assert_eq!(
            names,
            [
                ("sh".to_owned(), "/bin/sh".to_owned()),
                ("bash".to_owned(), "/bin/bash".to_owned()),
                ("fish".to_owned(), "/usr/bin/fish".to_owned()),
            ]
        );
    }
}
