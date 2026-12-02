// SPDX-License-Identifier: GPL-2.0-or-later
//! Built-in device definitions and the TOML loader.
//!
//! Adding a keyboard of a known family means adding a file under `data/` and
//! listing it in [`BUILTIN_SOURCES`]. No other code changes.

use std::sync::LazyLock;

use sidewinder_core::{DefError, DeviceDef, UsbId};

/// Why a definition could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// The TOML did not match the definition schema.
    #[error("invalid device definition: {0}")]
    Parse(#[from] toml::de::Error),
    /// The TOML parsed but the definition is inconsistent.
    #[error("inconsistent device definition `{id}`: {source}")]
    Invalid {
        /// Definition id.
        id: String,
        /// What is wrong.
        #[source]
        source: DefError,
    },
}

/// Parse and validate one definition.
///
/// # Errors
/// Returns [`LoadError`] if the text is not a valid definition.
pub fn parse(text: &str) -> Result<DeviceDef, LoadError> {
    let def: DeviceDef = toml::from_str(text)?;
    def.validate().map_err(|source| LoadError::Invalid {
        id: def.id.clone(),
        source,
    })?;
    Ok(def)
}

/// Source text of every built-in definition.
pub const BUILTIN_SOURCES: &[&str] = &[
    include_str!("../data/razer-blackwidow-v4-pro-75.toml"),
    include_str!("../data/razer-huntsman-elite.toml"),
];

static BUILTIN: LazyLock<Vec<DeviceDef>> = LazyLock::new(|| {
    BUILTIN_SOURCES
        .iter()
        .map(|text| parse(text).expect("built-in device definitions are checked by the test suite"))
        .collect()
});

/// All built-in definitions.
#[must_use]
pub fn builtin() -> &'static [DeviceDef] {
    &BUILTIN
}

/// Find the built-in definition for a USB id, with the matching id entry.
#[must_use]
pub fn find_by_usb(vid: u16, pid: u16) -> Option<(&'static DeviceDef, &'static UsbId)> {
    builtin().iter().find_map(|def| {
        def.usb
            .iter()
            .find(|id| id.vid == vid && id.pid == pid)
            .map(|id| (def, id))
    })
}

/// Where the kernel lists USB devices.
pub const SYSFS_USB: &str = "/sys/bus/usb/devices";

/// Whether the keyboard is on the USB bus right now, read from `sysfs_usb`
/// (normally [`SYSFS_USB`]). It only reads the kernel's device list: it
/// never talks to the keyboard and never changes its lighting, so it is safe to
/// ask at any time, unlike a lighting backend.
#[must_use]
pub fn is_connected(device: &DeviceDef, sysfs_usb: &std::path::Path) -> bool {
    let Ok(entries) = std::fs::read_dir(sysfs_usb) else {
        return false;
    };
    let hex = |dir: &std::path::Path, file: &str| {
        std::fs::read_to_string(dir.join(file))
            .ok()
            .and_then(|text| u16::from_str_radix(text.trim(), 16).ok())
    };
    entries.flatten().any(|entry| {
        let dir = entry.path();
        match (hex(&dir, "idVendor"), hex(&dir, "idProduct")) {
            (Some(vid), Some(pid)) => device.usb.iter().any(|id| id.vid == vid && id.pid == pid),
            _ => false,
        }
    })
}

/// The built-in definition for the keyboard on the USB bus right now, read from
/// `sysfs_usb` like [`is_connected`]. With none (or when the list cannot be
/// read) it is the first definition, so a program always has a model to show.
/// With several keyboards attached it is the first in [`builtin`] order.
#[must_use]
pub fn detect(sysfs_usb: &std::path::Path) -> &'static DeviceDef {
    let all = builtin();
    all.iter()
        .find(|device| is_connected(device, sysfs_usb))
        .unwrap_or(&all[0])
}
