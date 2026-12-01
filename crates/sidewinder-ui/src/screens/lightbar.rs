// SPDX-License-Identifier: GPL-2.0-or-later
//! The Lightbar screen: colours for the underglow LEDs.

use egui::Ui;
use sidewinder_core::DeviceDef;

use super::{Outcome, placeholder};
use crate::model::Document;

/// Draw the screen, editing `doc.lightbar`.
pub fn show(ui: &mut Ui, _device: &DeviceDef, _doc: &mut Document) -> Outcome {
    placeholder::show(ui, "Lightbar", "Choose colours for the underglow LEDs.")
}
