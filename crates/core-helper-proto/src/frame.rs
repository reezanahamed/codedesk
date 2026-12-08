//! Messages as bytes: the length (4 bytes, little-endian), then the message in the
//! postcard format.

use std::io::{self, Read, Write};

use core_common::limits::{HELPER_FRAME_MAX_BYTES, HELPER_NOISE_MAX_BYTES};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::ProtoError;

/// The first bytes the helper sends. Everything before them is text the server's shell
/// printed on its own.
pub const MAGIC: &[u8] = b"\0aterm-helper\0";

const LENGTH_BYTES: usize = 4;

/// Sends one message with one `write_all` (which may write in parts: writers shared
/// by several threads must be locked).
///
/// # Errors
/// The message is too long, or the other side is gone.
pub fn write_message(writer: &mut impl Write, message: &impl Serialize) -> Result<(), ProtoError> {
    // Checked before the memory is reserved.
    let length = postcard::experimental::serialized_size(message).map_err(ProtoError::Encode)?;
    if length > HELPER_FRAME_MAX_BYTES {
        return Err(ProtoError::TooLong(length));
    }
    let mut frame =
        postcard::to_extend(message, vec![0; LENGTH_BYTES]).map_err(ProtoError::Encode)?;
    let header = u32::try_from(length).map_err(|_| ProtoError::TooLong(length))?;
    frame[..LENGTH_BYTES].copy_from_slice(&header.to_le_bytes());
    writer.write_all(&frame)?;
    writer.flush()?;
    Ok(())
}

/// Waits for the next message. `None`: the other side has closed the connection.
///
/// # Errors
/// The connection broke, or what came is not a message.
pub fn read_message<T: DeserializeOwned>(reader: &mut impl Read) -> Result<Option<T>, ProtoError> {
    let mut header = [0; LENGTH_BYTES];
    // Only an end *between* two messages is a normal one.
    let first = loop {
        match reader.read(&mut header) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            result => break result?,
        }
    };
    if first == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut header[first..])?;
    let length = u32::from_le_bytes(header) as usize;
    // Checked before the memory is reserved.
    if length > HELPER_FRAME_MAX_BYTES {
        return Err(ProtoError::TooLong(length));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let (message, rest) = postcard::take_from_bytes(&body).map_err(ProtoError::Invalid)?;
    if !rest.is_empty() {
        return Err(ProtoError::ExtraBytes(rest.len()));
    }
    Ok(Some(message))
}

/// Reads up to and including [`MAGIC`]. Use a buffered reader: it reads byte by byte.
///
/// # Errors
/// [`ProtoError::NoMagic`] if something else answers.
pub fn skip_to_magic(reader: &mut impl Read) -> Result<(), ProtoError> {
    let mut matched = 0;
    let mut byte = [0];
    for _ in 0..HELPER_NOISE_MAX_BYTES + MAGIC.len() {
        match reader.read_exact(&mut byte) {
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => break,
            result => result?,
        }
        // A wrong byte can only be the start of a new try: the first byte of MAGIC
        // comes back only as its last one.
        matched = if byte[0] == MAGIC[matched] {
            matched + 1
        } else {
            usize::from(byte[0] == MAGIC[0])
        };
        if matched == MAGIC.len() {
            return Ok(());
        }
    }
    Err(ProtoError::NoMagic)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_come_back_one_by_one() {
        let mut bytes = Vec::new();
        write_message(&mut bytes, &"one".to_owned()).unwrap();
        write_message(&mut bytes, &"two".to_owned()).unwrap();
        let mut reader = bytes.as_slice();
        let mut next = || read_message::<String>(&mut reader).unwrap();
        assert_eq!(next().as_deref(), Some("one"));
        assert_eq!(next().as_deref(), Some("two"));
        assert_eq!(next(), None);
    }

    #[test]
    fn an_end_inside_a_message_is_an_error() {
        let mut bytes = Vec::new();
        write_message(&mut bytes, &"hello".to_owned()).unwrap();
        for cut in 1..bytes.len() {
            let result = read_message::<String>(&mut &bytes[..cut]);
            assert!(matches!(result, Err(ProtoError::Io(_))), "cut at {cut}");
        }
    }

    #[test]
    fn long_messages_are_refused_on_both_sides() {
        let long = "x".repeat(HELPER_FRAME_MAX_BYTES);
        let written = write_message(&mut Vec::new(), &long);
        assert!(matches!(written, Err(ProtoError::TooLong(_))));
        let read = read_message::<String>(&mut [0xff_u8; 8].as_slice());
        assert!(matches!(read, Err(ProtoError::TooLong(_))));
    }

    #[test]
    fn a_message_with_bytes_after_its_end_is_refused() {
        let mut bytes = Vec::new();
        write_message(&mut bytes, &"hello".to_owned()).unwrap();
        // One more byte in the body, and in the length.
        bytes.push(0);
        let length = u32::from_le_bytes(bytes[..LENGTH_BYTES].try_into().unwrap()) + 1;
        bytes[..LENGTH_BYTES].copy_from_slice(&length.to_le_bytes());
        let read = read_message::<String>(&mut bytes.as_slice());
        assert!(matches!(read, Err(ProtoError::ExtraBytes(1))), "{read:?}");
    }

    #[test]
    fn text_before_the_magic_is_skipped() {
        let mut bytes = b"Welcome!\r\n\0aterm\0".to_vec();
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(b"rest");
        let mut reader = bytes.as_slice();
        skip_to_magic(&mut reader).unwrap();
        assert_eq!(reader, b"rest");
    }

    #[test]
    fn something_else_is_not_the_helper() {
        let missing = skip_to_magic(&mut b"sh: not found".as_slice());
        assert!(matches!(missing, Err(ProtoError::NoMagic)));
        let endless = skip_to_magic(&mut io::repeat(b'x'));
        assert!(matches!(endless, Err(ProtoError::NoMagic)));
    }
}
