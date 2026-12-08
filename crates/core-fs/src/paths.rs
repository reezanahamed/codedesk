//! Path validation (tech-spec §7): every path from the UI must stay inside an
//! opened folder, also after following symlinks.

use std::path::{Component, Path, PathBuf};

use crate::error::FsError;

/// Turns `rel` (a `/`-separated path relative to `root`, `""` = the root itself)
/// into an absolute, canonical path that is guaranteed to be inside `root`.
///
/// `root` must already be canonical. Symlinks are followed, so a link inside the
/// folder that points outside it is rejected with [`FsError::OutsideRoot`].
///
/// # Errors
/// [`FsError::InvalidPath`] for NUL bytes or absolute `rel`; [`FsError::OutsideRoot`]
/// when the result leaves `root`; [`FsError::NotFound`] when it doesn't exist.
pub fn resolve_inside(root: &Path, rel: &str) -> Result<PathBuf, FsError> {
    let joined = join_relative(root, rel)?;
    let canonical = joined.canonicalize()?;
    if canonical.starts_with(root) {
        Ok(canonical)
    } else {
        Err(FsError::OutsideRoot)
    }
}

/// `root` + `rel` without touching the disk. Rejects anything that isn't a plain
/// relative path (`..` is rejected too: the UI never sends it, so it's a bug or an attack).
///
/// # Errors
/// [`FsError::InvalidPath`] or [`FsError::OutsideRoot`] as described above.
pub fn join_relative(root: &Path, rel: &str) -> Result<PathBuf, FsError> {
    if rel.contains('\0') {
        return Err(FsError::InvalidPath);
    }
    let rel_path = Path::new(rel);
    let mut joined = root.to_path_buf();
    for component in rel_path.components() {
        match component {
            Component::Normal(part) => joined.push(part),
            Component::CurDir => {}
            Component::ParentDir => return Err(FsError::OutsideRoot),
            Component::RootDir | Component::Prefix(_) => return Err(FsError::InvalidPath),
        }
    }
    Ok(joined)
}

/// Turns a path as programs print it (`./src/a.ts`, `src/../a.ts`, or absolute
/// inside `root`) into the UI's relative format, without touching the disk.
/// `None` when it can't be a path inside `root`. Not a security check: the
/// result still goes through [`resolve_inside`].
#[must_use]
pub fn tidy_path(root: &Path, text: &str) -> Option<String> {
    let path = Path::new(text);
    let rel = if path.is_absolute() {
        path.strip_prefix(root).ok()?
    } else {
        path
    };
    let mut parts: Vec<&str> = Vec::new();
    for component in rel.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str()?),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts.join("/"))
}

/// `path` relative to `root` as `/`-separated text (`""` for the root itself),
/// or `None` when `path` isn't inside `root`. The UI's path format.
#[must_use]
pub fn relative_text(root: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(root).ok()?;
    let parts: Vec<String> = rest
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(parts.join("/"))
}

/// Canonical form of a folder the user opened (must exist and be a folder).
///
/// # Errors
/// [`FsError::NotFound`] / [`FsError::NotAFolder`] / [`FsError::InvalidPath`] (relative path).
pub fn canonical_root(path: &Path) -> Result<PathBuf, FsError> {
    if !path.is_absolute() {
        return Err(FsError::InvalidPath);
    }
    let canonical = path.canonicalize()?;
    if canonical.is_dir() {
        Ok(canonical)
    } else {
        Err(FsError::NotAFolder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_rejects_escapes_and_absolute_paths() {
        let root = Path::new("/r");
        assert_eq!(join_relative(root, "a/b").unwrap(), Path::new("/r/a/b"));
        assert_eq!(join_relative(root, "").unwrap(), Path::new("/r"));
        assert_eq!(join_relative(root, "./a").unwrap(), Path::new("/r/a"));
        assert!(matches!(
            join_relative(root, "../x"),
            Err(FsError::OutsideRoot)
        ));
        assert!(matches!(
            join_relative(root, "a/../../x"),
            Err(FsError::OutsideRoot)
        ));
        assert!(matches!(
            join_relative(root, "/etc"),
            Err(FsError::InvalidPath)
        ));
        assert!(matches!(
            join_relative(root, "a\0b"),
            Err(FsError::InvalidPath)
        ));
    }

    #[test]
    fn tidy_path_handles_printed_paths() {
        let root = Path::new("/r/shop");
        let tidy = |text| tidy_path(root, text);
        assert_eq!(tidy("src/a.ts").as_deref(), Some("src/a.ts"));
        assert_eq!(tidy("./src//a.ts").as_deref(), Some("src/a.ts"));
        assert_eq!(tidy("src/../a.ts").as_deref(), Some("a.ts"));
        assert_eq!(tidy("/r/shop/src/a.ts").as_deref(), Some("src/a.ts"));
        assert_eq!(tidy("../other/a.ts"), None);
        assert_eq!(tidy("/r/shop/../secret"), None);
        assert_eq!(tidy("/r/shopping/a.ts"), None);
        assert_eq!(tidy("/etc/passwd"), None);
    }

    #[test]
    fn relative_text_uses_slashes() {
        let root = Path::new("/r");
        assert_eq!(relative_text(root, Path::new("/r")).unwrap(), "");
        assert_eq!(
            relative_text(root, Path::new("/r/a/b.ts")).unwrap(),
            "a/b.ts"
        );
        assert_eq!(relative_text(root, Path::new("/other")), None);
    }
}
