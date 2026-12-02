// SPDX-License-Identifier: GPL-2.0-or-later
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::wire::{OverridesWire, SettingsWire};

/// Protocol version. Bumped on an incompatible change.
pub const VERSION: u32 = 1;

/// Longest request or response line, in bytes. A longer line is a protocol
/// error, so one bad peer cannot make the daemon buffer without limit.
pub const MAX_LINE: usize = 1024 * 1024;

/// Where the daemon listens: `$XDG_RUNTIME_DIR/sidewinder.sock`, falling back to
/// `/tmp/sidewinder-<uid>.sock` (the real user id) when there is no runtime directory.
#[must_use]
pub fn socket_path() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        Some(dir) => dir.join("sidewinder.sock"),
        None => PathBuf::from(format!(
            "/tmp/sidewinder-{}.sock",
            rustix::process::getuid().as_raw()
        )),
    }
}

/// A saved profile on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileWire {
    /// Stable id.
    pub id: String,
    /// Name shown to the user.
    pub name: String,
    /// Effect, parameters and brightness.
    pub settings: SettingsWire,
    /// Painted keys and custom underglow.
    #[serde(default)]
    pub overrides: OverridesWire,
}

/// One request, sent as a single line of JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    /// Daemon and device state. Never touches the keyboard.
    Status,
    /// Send these settings to the keyboard.
    Apply {
        /// What to show.
        settings: SettingsWire,
        /// Painted keys and custom underglow.
        #[serde(default)]
        overrides: OverridesWire,
    },
    /// List saved profiles. Never touches the keyboard.
    Profiles,
    /// Send a saved profile (by id or exact name) to the keyboard.
    ApplyProfile {
        /// Profile id or name.
        profile: String,
    },
    /// Save a profile, replacing one with the same id or creating a new one.
    SaveProfile {
        /// The profile to store.
        profile: ProfileWire,
    },
    /// Delete a profile. The last profile cannot be deleted.
    DeleteProfile {
        /// Profile id.
        profile: String,
    },
}

/// Why a request failed, in terms a caller can act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The request itself is malformed or names something unknown.
    Invalid,
    /// A safety rule refuses it (brightness floor, black colour).
    Safety,
    /// The keyboard or its backend failed.
    Backend,
    /// No such profile.
    NotFound,
    /// A profile file could not be read or written.
    Storage,
}

/// What the daemon knows about the keyboard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceStatus {
    /// Device definition id.
    pub id: String,
    /// Name shown to the user.
    pub name: String,
    /// Whether the backend has found the keyboard.
    pub connected: bool,
}

/// The daemon's state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusWire {
    /// Protocol version.
    pub version: u32,
    /// The keyboard, if one is configured.
    pub device: Option<DeviceStatus>,
    /// Id of the software effect currently streaming, if any.
    pub streaming: Option<String>,
    /// What was last sent to the keyboard, if anything. Empty after a start:
    /// the daemon never sends lighting by itself.
    pub last_applied: Option<SettingsWire>,
    /// Id of the profile last applied, if it was one.
    pub active_profile: Option<String>,
}

/// One response, sent as a single line of JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Response {
    /// The daemon's state.
    Status(StatusWire),
    /// Settings were sent to the keyboard.
    Applied {
        /// Effect that is now showing.
        effect: String,
    },
    /// The saved profiles.
    Profiles {
        /// All profiles in order.
        profiles: Vec<ProfileWire>,
        /// Id of the profile last applied.
        active: Option<String>,
    },
    /// A profile was saved or deleted.
    Done,
    /// The request failed.
    Error {
        /// What kind of failure.
        code: ErrorCode,
        /// A sentence for the user.
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_use_a_cmd_tag_and_round_trip() {
        let request = Request::ApplyProfile {
            profile: "daily".to_owned(),
        };
        let text = serde_json::to_string(&request).unwrap();
        assert_eq!(text, r#"{"cmd":"apply_profile","profile":"daily"}"#);
        assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), request);
        assert_eq!(
            serde_json::from_str::<Request>(r#"{"cmd":"status"}"#).unwrap(),
            Request::Status
        );
    }

    #[test]
    fn an_unknown_command_does_not_parse() {
        assert!(serde_json::from_str::<Request>(r#"{"cmd":"off"}"#).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"cmd":"rescue_light"}"#).is_err());
    }

    #[test]
    fn errors_carry_a_code_and_a_message() {
        let response = Response::Error {
            code: ErrorCode::Safety,
            message: "too dim".to_owned(),
        };
        let text = serde_json::to_string(&response).unwrap();
        assert!(
            text.contains(r#""result":"error""#) && text.contains(r#""code":"safety""#),
            "{text}"
        );
    }
}
