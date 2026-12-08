//! `Location`: where a tab, folder or file lives — this computer or an SSH host.
//!
//! Used everywhere a path or session can be remote, so the UI never special-cases SSH.

use serde::{Deserialize, Serialize};

use crate::ids::ConnectionId;

/// This computer, or a server reached through an SSH connection.
///
/// JSON shape (matches `Location` in `src/lib/ipc/types.ts`):
/// `{"kind":"local"}` or `{"kind":"remote","connectionId":"<uuid>"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Location {
    /// This computer.
    Local,
    /// A server, through the given SSH connection.
    Remote {
        /// The SSH connection used to reach the server.
        connection_id: ConnectionId,
    },
}

impl Location {
    /// `true` for [`Location::Local`].
    #[must_use]
    pub fn is_local(&self) -> bool {
        matches!(self, Self::Local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_serde_round_trip() {
        let json = serde_json::to_string(&Location::Local).unwrap();
        assert_eq!(json, r#"{"kind":"local"}"#);
        assert_eq!(
            serde_json::from_str::<Location>(&json).unwrap(),
            Location::Local
        );
    }

    #[test]
    fn remote_serde_round_trip_uses_camel_case() {
        let connection_id = ConnectionId::new();
        let location = Location::Remote { connection_id };
        let json = serde_json::to_string(&location).unwrap();
        assert_eq!(
            json,
            format!(r#"{{"kind":"remote","connectionId":"{connection_id}"}}"#)
        );
        assert_eq!(serde_json::from_str::<Location>(&json).unwrap(), location);
    }

    #[test]
    fn is_local() {
        assert!(Location::Local.is_local());
        assert!(
            !Location::Remote {
                connection_id: ConnectionId::new()
            }
            .is_local()
        );
    }

    #[test]
    fn rejects_unknown_kind() {
        assert!(serde_json::from_str::<Location>(r#"{"kind":"moon"}"#).is_err());
    }
}
