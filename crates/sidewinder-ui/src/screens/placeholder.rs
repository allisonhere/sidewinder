// SPDX-License-Identifier: GPL-2.0-or-later
//! The empty state for screens that are designed in a later step.

use egui::{Align, Layout, RichText, TextStyle, Ui};

use crate::theme::tokens::{size, space};
use crate::theme::{color, palette};

/// Say what this screen will do and that it is not built yet.
pub fn show(ui: &mut Ui, title: &str, purpose: &str) -> super::Outcome {
    let p = palette(ui.ctx());
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(ui.available_height() * 0.28);
        ui.label(
            RichText::new(title)
                .text_style(TextStyle::Heading)
                .color(color(p.text)),
        );
        ui.add_space(space::XS);
        ui.label(
            RichText::new(purpose)
                .size(size::BODY)
                .color(color(p.text_muted)),
        );
        ui.add_space(space::SM);
        ui.label(
            RichText::new("This screen is designed in a later step.")
                .size(size::CAPTION)
                .color(color(p.text_muted)),
        );
    });
    super::Outcome::default()
}
