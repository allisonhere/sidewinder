// SPDX-License-Identifier: GPL-2.0-or-later
//! How sidewinder talks to a keyboard.
//!
//! The [`Backend`] trait is the only thing the daemon sees: detect the
//! keyboard, send a firmware effect as one command, or stream one frame of
//! per-LED colours. [`OpenRgbBackend`] implements it on top of OpenRGB (the
//! command line for firmware effects, the SDK network protocol for frames);
//! [`RecordingBackend`] implements it for tests. [`OpenRgbServer`] supervises
//! the long-running `openrgb --server` process that frames need.
//!
//! Nothing here changes lighting unless a caller asks: constructing a backend,
//! [`Backend::detect`], building arguments and constructing an
//! [`OpenRgbServer`] (which stays idle until asked to run) are all read-only.

mod backend;
mod error;
mod firmware;
mod openrgb;
mod recording;
mod sdk;
mod server;

pub use backend::{Backend, DeviceInfo};
pub use error::BackendError;
pub use firmware::firmware_args;
pub use openrgb::{OpenRgbBackend, OpenRgbConfig};
pub use recording::{Call, RecordingBackend};
pub use server::{OpenRgbServer, ServerTimings};
