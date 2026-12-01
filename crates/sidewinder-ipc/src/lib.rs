// SPDX-License-Identifier: GPL-2.0-or-later
//! The wire format of sidewinder: how settings, overrides and profiles look as
//! JSON, and the request/response protocol the daemon speaks over its unix
//! socket (one JSON object per line).
//!
//! The same shapes are stored in profile files, so a profile is readable and
//! editable by hand.

mod client;
mod protocol;
mod wire;

pub use client::request;
pub use protocol::{
    DeviceStatus, ErrorCode, MAX_LINE, ProfileWire, Request, Response, StatusWire, VERSION,
    socket_path,
};
pub use wire::{OverridesWire, SettingsWire, WireError};
