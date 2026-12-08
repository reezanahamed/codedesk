//! Typed IDs. Each one wraps a UUID, so a `TabId` can never be passed where a
//! `SessionId` is expected. On the wire (JSON / IPC) they are plain UUID strings.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::CommonError;

/// Defines a UUID-backed ID newtype with the same API for every ID kind.
macro_rules! define_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            /// Creates a new random (v4) ID.
            #[must_use]
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }

            /// The inner UUID.
            #[must_use]
            pub fn as_uuid(&self) -> Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl FromStr for $name {
            type Err = CommonError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Uuid::parse_str(value)
                    .map(Self)
                    .map_err(|_| CommonError::InvalidId {
                        kind: stringify!($name),
                        value: value.to_owned(),
                    })
            }
        }
    };
}

define_id!(
    /// One terminal session (a PTY, local or on a server).
    SessionId
);
define_id!(
    /// One SSH connection to a host.
    ConnectionId
);
define_id!(
    /// One saved SSH host.
    HostId
);
define_id!(
    /// One tab in the tab bar (a session plus its folder).
    TabId
);
define_id!(
    /// One file-system watch on a folder.
    WatchId
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_ids_are_unique() {
        assert_ne!(SessionId::new(), SessionId::new());
        assert_ne!(TabId::default(), TabId::default());
    }

    #[test]
    fn display_and_parse_round_trip() {
        let id = ConnectionId::new();
        let parsed: ConnectionId = id.to_string().parse().unwrap();
        assert_eq!(parsed, id);
    }

    #[test]
    fn parse_rejects_non_uuid() {
        let error = "not-a-uuid".parse::<WatchId>().unwrap_err();
        assert_eq!(
            error,
            CommonError::InvalidId {
                kind: "WatchId",
                value: "not-a-uuid".into()
            }
        );
    }

    #[test]
    fn serializes_as_plain_uuid_string() {
        let id = SessionId::new();
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, format!("\"{id}\""));
        let back: SessionId = serde_json::from_str(&json).unwrap();
        assert_eq!(back, id);
    }
}
