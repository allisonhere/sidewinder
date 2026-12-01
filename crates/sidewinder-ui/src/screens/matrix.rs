// SPDX-License-Identifier: GPL-2.0-or-later
//! The Matrix screen: paint individual keys.

use egui::Ui;
use sidewinder_core::DeviceDef;

use super::{Outcome, placeholder};
use crate::model::Document;

/// Draw the screen, editing `doc.matrix`.
pub fn show(ui: &mut Ui, _device: &DeviceDef, _doc: &mut Document) -> Outcome {
    placeholder::show(ui, "Keyboard matrix", "Paint individual keys and regions.")
}
