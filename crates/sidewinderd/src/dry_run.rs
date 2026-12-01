// SPDX-License-Identifier: GPL-2.0-or-later
use sidewinder_backend::{Backend, BackendError, DeviceInfo};
use sidewinder_core::DeviceDef;
use sidewinder_engine::{Frame, Settings};

/// A backend that sends nothing. It reports commands on stderr, so the daemon,
/// the CLI and the UI can be tried without touching the keyboard.
#[derive(Debug, Default)]
pub struct DryRun {
    frames: u64,
}

impl Backend for DryRun {
    fn detect(&mut self, device: &DeviceDef) -> Result<DeviceInfo, BackendError> {
        Ok(DeviceInfo {
            name: format!("{} (dry run)", device.name),
        })
    }

    fn apply_firmware(
        &mut self,
        _device: &DeviceDef,
        settings: &Settings,
    ) -> Result<(), BackendError> {
        eprintln!(
            "dry run: would send firmware effect {} at {}%",
            settings.effect.as_str(),
            settings.brightness
        );
        Ok(())
    }

    fn send_frame(&mut self, _device: &DeviceDef, frame: &Frame) -> Result<(), BackendError> {
        self.frames += 1;
        if self.frames == 1 || self.frames.is_multiple_of(300) {
            eprintln!(
                "dry run: frame {} ({} cells)",
                self.frames,
                frame.cells().len()
            );
        }
        Ok(())
    }
}
