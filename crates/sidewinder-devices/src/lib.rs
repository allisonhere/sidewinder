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
pub const BUILTIN_SOURCES: &[&str] = &[include_str!("../data/razer-blackwidow-v4-pro-75.toml")];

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
