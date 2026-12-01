// SPDX-License-Identifier: GPL-2.0-or-later
//! The Profiles screen: save, load and manage lighting profiles.

use egui::Ui;
use sidewinder_core::DeviceDef;

use super::{Outcome, placeholder};
use crate::model::Document;

/// What the Profiles screen remembers between frames.
#[derive(Debug, Default)]
pub struct ProfilesState {}

/// Draw the screen. `doc` is the draft being edited; `applied` is what the
/// keyboard currently shows.
pub fn show(
    ui: &mut Ui,
    _state: &mut ProfilesState,
    _doc: &mut Document,
    _applied: &Document,
    _device: &DeviceDef,
) -> Outcome {
    placeholder::show(ui, "Profiles", "Save, load and rename lighting profiles.")
}
