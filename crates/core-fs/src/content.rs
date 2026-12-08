//! What the viewer gets for a file: text, image, binary or "too large"
//! (tech-spec §5 core-fs).

use std::io::Read;
use std::path::Path;

use core_common::limits::{BINARY_SNIFF_BYTES, VIEWER_MAX_FILE_BYTES, VIEWER_MAX_IMAGE_BYTES};
use serde::{Deserialize, Serialize};

use crate::error::FsError;
use crate::fs::FsStat;

/// Cheap "did it change?" check: size + last change time. The viewer sends the
/// one it shows, so an unchanged file isn't read and sent again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileVersion {
    /// Size in bytes.
    pub size: u64,
    /// Last change, Unix time in ms.
    pub modified_ms: u64,
}

impl From<FsStat> for FileVersion {
    fn from(stat: FsStat) -> Self {
        Self {
            size: stat.size,
            modified_ms: stat.modified_ms,
        }
    }
}

/// How much of a text file to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReadMode {
    /// The whole file; above the limit only [`FileContent::TooLarge`].
    #[default]
    Whole,
    /// "Show first 5 MB": cut a bigger file at the limit.
    FirstPart,
}

/// A file's content for the viewer. JSON: `{"kind":"text","text":"…",…}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum FileContent {
    /// Text, as UTF-8 (without a byte-order mark).
    Text {
        /// The text.
        text: String,
        /// Some bytes weren't valid UTF-8 and were replaced by `�`.
        lossy: bool,
        /// Only the first part is here (the file is above the limit).
        truncated: bool,
    },
    /// An image; its bytes come separately ([`crate::FileSystem::read_image`]).
    Image {
        /// MIME type, e.g. `image/png`.
        mime: &'static str,
    },
    /// Not text (a NUL byte near the start), or an image too big to preview.
    Binary,
    /// Text above `VIEWER_MAX_FILE_BYTES`: ask first (mockup screen 10).
    TooLarge,
}

/// Result of [`crate::FileSystem::read_file`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRead {
    /// Version the content belongs to.
    pub version: FileVersion,
    /// The content; `None` when the file still has the known version.
    pub content: Option<FileContent>,
}

/// Image type from the first bytes (never from the name, except SVG, which is text).
#[must_use]
pub fn image_mime(name: &Path, head: &[u8]) -> Option<&'static str> {
    let is_svg = name
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"));
    match head {
        [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        [
            _,
            _,
            _,
            _,
            b'f',
            b't',
            b'y',
            b'p',
            b'a',
            b'v',
            b'i',
            b'f' | b's',
            ..,
        ] => Some("image/avif"),
        // "BM" alone could start a text file: also require the reserved zero bytes.
        [b'B', b'M', _, _, _, _, 0, 0, 0, 0, ..] => Some("image/bmp"),
        [0, 0, 1, 0, count, 0, ..] if *count > 0 => Some("image/x-icon"),
        _ if is_svg && !head.contains(&0) => Some("image/svg+xml"),
        _ => None,
    }
}

/// Reads up to `limit` bytes.
///
/// # Errors
/// What `reader` returns.
pub fn read_up_to(reader: impl Read, limit: u64) -> Result<Vec<u8>, FsError> {
    let mut bytes = Vec::new();
    reader.take(limit).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Decides the kind from the first bytes, then reads the rest only if needed.
/// `size` is what the file system reports; reading is bounded either way.
/// Shared by every [`crate::FileSystem`], so kinds and limits are the same.
///
/// # Errors
/// What `reader` returns.
pub fn read_content(
    path: &Path,
    size: u64,
    mode: ReadMode,
    mut reader: impl Read,
) -> Result<FileContent, FsError> {
    let mut bytes = read_up_to(&mut reader, BINARY_SNIFF_BYTES as u64)?;
    if let Some(mime) = image_mime(path, &bytes) {
        return Ok(if size > VIEWER_MAX_IMAGE_BYTES {
            FileContent::Binary
        } else {
            FileContent::Image { mime }
        });
    }
    if bytes.contains(&0) {
        return Ok(FileContent::Binary);
    }
    if size > VIEWER_MAX_FILE_BYTES && mode == ReadMode::Whole {
        return Ok(FileContent::TooLarge);
    }
    // One byte more than allowed tells whether there is more (the file may have
    // grown since `size` was read).
    let rest = VIEWER_MAX_FILE_BYTES + 1 - bytes.len() as u64;
    bytes.extend(read_up_to(&mut reader, rest)?);
    let truncated = bytes.len() as u64 > VIEWER_MAX_FILE_BYTES;
    if truncated {
        if mode == ReadMode::Whole {
            return Ok(FileContent::TooLarge);
        }
        bytes.truncate(usize::try_from(VIEWER_MAX_FILE_BYTES).unwrap_or(usize::MAX));
        drop_partial_char(&mut bytes);
    }
    let (text, lossy) = decode(bytes);
    Ok(FileContent::Text {
        text,
        lossy,
        truncated,
    })
}

/// Cutting at a byte limit can split the last character; drop its first half.
fn drop_partial_char(bytes: &mut Vec<u8>) {
    // A UTF-8 character has at most 4 bytes, so only the last 3 can be a half one.
    let tail_start = bytes.len().saturating_sub(3);
    let start = (tail_start..bytes.len())
        .rev()
        .find(|&i| bytes[i] & 0b1100_0000 != 0b1000_0000);
    if let Some(start) = start
        && std::str::from_utf8(&bytes[start..]).is_err_and(|error| error.error_len().is_none())
    {
        bytes.truncate(start);
    }
}

/// UTF-8 text without a byte-order mark; invalid bytes become `�` (`true`).
fn decode(bytes: Vec<u8>) -> (String, bool) {
    const BOM: char = '\u{feff}';
    let (mut text, lossy) = match String::from_utf8(bytes) {
        Ok(text) => (text, false),
        Err(error) => (String::from_utf8_lossy(error.as_bytes()).into_owned(), true),
    };
    if text.starts_with(BOM) {
        text.drain(..BOM.len_utf8());
    }
    (text, lossy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mime(name: &str, head: &[u8]) -> Option<&'static str> {
        image_mime(Path::new(name), head)
    }

    #[test]
    fn images_are_found_by_their_bytes() {
        assert_eq!(mime("x", b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(mime("x.txt", b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!(mime("x", b"GIF89a.."), Some("image/gif"));
        assert_eq!(mime("x", b"RIFF\x01\x02\x03\x04WEBP"), Some("image/webp"));
        assert_eq!(mime("x", b"\0\0\0\x20ftypavif"), Some("image/avif"));
        assert_eq!(mime("x", b"BM\x01\x02\x03\x04\0\0\0\0"), Some("image/bmp"));
        assert_eq!(mime("x", b"\0\0\x01\0\x02\0"), Some("image/x-icon"));
        assert_eq!(mime("a.SVG", b"<svg>"), Some("image/svg+xml"));
    }

    #[test]
    fn names_alone_dont_make_an_image() {
        assert_eq!(mime("fake.png", b"hello"), None);
        assert_eq!(mime("notes.txt", b"BMW is a car maker"), None);
        assert_eq!(mime("a.svg", b"<s\0g>"), None);
    }

    #[test]
    fn half_characters_at_the_cut_are_dropped() {
        for (input, expected) in [
            ("ab€".as_bytes()[..4].to_vec(), "ab"),
            ("ab€".as_bytes().to_vec(), "ab€"),
            ("a😀".as_bytes()[..4].to_vec(), "a"),
            (b"abc".to_vec(), "abc"),
        ] {
            let mut bytes = input;
            drop_partial_char(&mut bytes);
            assert_eq!(bytes, expected.as_bytes());
        }
    }

    #[test]
    fn json_shape() {
        let text = FileContent::Text {
            text: "hi".into(),
            lossy: false,
            truncated: true,
        };
        assert_eq!(
            serde_json::to_value(text).unwrap(),
            serde_json::json!({ "kind": "text", "text": "hi", "lossy": false, "truncated": true })
        );
        assert_eq!(
            serde_json::to_value(FileContent::TooLarge).unwrap(),
            serde_json::json!({ "kind": "tooLarge" })
        );
        assert_eq!(
            serde_json::from_str::<ReadMode>("\"firstPart\"").unwrap(),
            ReadMode::FirstPart
        );
    }
}
