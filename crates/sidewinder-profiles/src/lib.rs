// SPDX-License-Identifier: GPL-2.0-or-later
//! Saved lighting profiles and the file they live in.
//!
//! A [`Collection`] is the list of profiles plus which one is active. A
//! [`Store`] reads and writes it as human-editable JSON. Loading never writes:
//! the daemon decides when to save, and a file that cannot be understood is
//! reported as [`StoreError::Corrupt`] and left exactly as it is, so the user
//! can recover it.

mod collection;
mod legacy;
mod store;

pub use collection::{Collection, MAX_PROFILES, Profile};
pub use legacy::{import_legacy, legacy_path};
pub use store::{Store, StoreError};
