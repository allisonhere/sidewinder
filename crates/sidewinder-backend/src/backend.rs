// SPDX-License-Identifier: GPL-2.0-or-later
use sidewinder_core::DeviceDef;
use sidewinder_engine::{Frame, Settings};

use crate::BackendError;

/// What a backend reports about the keyboard it found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// The name the backend gives the device, for example
    /// `Razer Blackwidow V4 Pro 75% (Wired)`.
    pub name: String,
}

/// A way to reach one keyboard. Calls are blocking and bounded in time; the
/// daemon decides which thread makes them.
pub trait Backend: Send {
    /// Read-only: is the keyboard visible? Never changes lighting.
    ///
    /// # Errors
    /// [`BackendError::NotFound`] when the backend does not list the keyboard.
    fn detect(&mut self, device: &DeviceDef) -> Result<DeviceInfo, BackendError>;

    /// Send a firmware effect as one command. The caller has already
    /// safety-checked `settings`.
    ///
    /// # Errors
    /// [`BackendError::Unsupported`] for a software effect, otherwise whatever
    /// the command reports.
    fn apply_firmware(
        &mut self,
        device: &DeviceDef,
        settings: &Settings,
    ) -> Result<(), BackendError>;

    /// Send one frame of per-LED colours in wire order: every matrix cell,
    /// gaps included, already scaled by brightness.
    ///
    /// # Errors
    /// [`BackendError::Protocol`] when the frame does not match the device's
    /// LED count; nothing is sent then.
    fn send_frame(&mut self, device: &DeviceDef, frame: &Frame) -> Result<(), BackendError>;
}
