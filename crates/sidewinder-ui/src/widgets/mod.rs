// SPDX-License-Identifier: GPL-2.0-or-later
//! Custom widgets. Each reads the active palette from the egui context, draws
//! every state (rest, hover, pressed, focus, disabled) and exposes an
//! accessible name.

mod button;
mod card;
mod colour;
mod effect_card;
mod keyboard;
mod nav;
mod segmented;
mod slider;

pub use button::{primary_button, shortcut_hint};
pub use card::{ChipTone, card, chip, section_label};
pub use colour::colour_field;
pub use effect_card::effect_card;
pub use keyboard::{KeyboardPreview, document_preview, keyboard_preview};
pub use nav::nav_item;
pub use segmented::segmented;
pub use slider::slider;

use egui::{CornerRadius, Rect, Stroke, StrokeKind, Ui};

use crate::theme::{color, palette};

/// Draw the keyboard focus ring around `rect`.
pub(crate) fn paint_focus(ui: &Ui, rect: Rect, radius: f32) {
    let ring = color(palette(ui.ctx()).focus);
    ui.painter().rect_stroke(
        rect.expand(2.0),
        CornerRadius::same((radius + 2.0).round() as u8),
        Stroke::new(2.0, ring),
        StrokeKind::Outside,
    );
}
