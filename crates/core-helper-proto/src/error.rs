//! Errors while talking.

use std::io;

use core_common::ErrorCode;
use thiserror::Error;

/// The conversation between the app and the helper broke. Both sides use it, so
/// the texts don't say which side went away.
#[derive(Debug, Error)]
pub enum ProtoError {
    /// Reading or writing failed, also when the other side is gone.
    #[error("the helper connection broke: {0}")]
    Io(#[from] io::Error),
    /// A message is longer than allowed.
    #[error("a message of {0} bytes is too long")]
    TooLong(usize),
    /// A message that came can't be read.
    #[error("a message can't be read: {0}")]
    Invalid(postcard::Error),
    /// A message that came has bytes after its end (the two sides disagree).
    #[error("a message has {0} bytes too many")]
    ExtraBytes(usize),
    /// A message to send can't be written as bytes.
    #[error("a message can't be sent: {0}")]
    Encode(postcard::Error),
    /// The helper didn't start (its output ended), or something else answered.
    #[error("the helper didn't start, or something else answered")]
    NoMagic,
}

impl ErrorCode for ProtoError {
    fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "helper_io",
            Self::TooLong(_) => "helper_message_too_long",
            Self::Invalid(_) | Self::ExtraBytes(_) => "helper_message_invalid",
            Self::Encode(_) => "helper_message_unsendable",
            Self::NoMagic => "helper_no_answer",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable() {
        let io = ProtoError::from(io::Error::other("x"));
        assert_eq!(io.code(), "helper_io");
        assert_eq!(ProtoError::TooLong(1).code(), "helper_message_too_long");
        let invalid = ProtoError::Invalid(postcard::Error::DeserializeUnexpectedEnd);
        assert_eq!(invalid.code(), "helper_message_invalid");
        assert_eq!(ProtoError::ExtraBytes(1).code(), "helper_message_invalid");
        let encode = ProtoError::Encode(postcard::Error::SerializeBufferFull);
        assert_eq!(encode.code(), "helper_message_unsendable");
        assert_eq!(ProtoError::NoMagic.code(), "helper_no_answer");
    }
}
