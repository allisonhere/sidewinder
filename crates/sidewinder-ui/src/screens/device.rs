// SPDX-License-Identifier: GPL-2.0-or-later
//! The Device screen: connection, hardware facts and the safety rules.

use egui::Ui;
use sidewinder_core::DeviceDef;

use super::{Outcome, placeholder};

/// Draw the screen.
pub fn show(ui: &mut Ui, _device: &DeviceDef) -> Outcome {
    placeholder::show(ui, "Device", "Connection, battery and safety status.")
}
