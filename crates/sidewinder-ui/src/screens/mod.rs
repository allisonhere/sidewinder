// SPDX-License-Identifier: GPL-2.0-or-later
//! One module per screen.

pub mod device;
pub mod lightbar;
pub mod lighting;
pub mod matrix;
pub mod placeholder;
pub mod profiles;

use egui::{Align, Layout, ScrollArea, Ui, Vec2};

/// Widest the page content grows; wider windows centre it.
pub const CONTENT_MAX_WIDTH: f32 = 1240.0;

/// Space above a page title and the gap below it. Tight on purpose: vertical
/// room is what decides whether a screen fits without scrolling.
pub const TITLE_TOP: f32 = crate::theme::tokens::space::SM;
/// Gap between a page title and the content.
pub const TITLE_GAP: f32 = crate::theme::tokens::space::MD;

/// Space left at the bottom of a page.
pub const PAGE_BOTTOM: f32 = crate::theme::tokens::space::LG;

/// The frame every screen draws into: a vertical scroll area (a fallback, not
/// the plan) around content centred at most [`CONTENT_MAX_WIDTH`] wide.
/// `content` receives the viewport height, so a screen can choose a roomier
/// layout when the window is tall. The returned [`Outcome`] reports whether the
/// page actually scrolls.
pub fn page(ui: &mut Ui, content: impl FnOnce(&mut Ui, f32)) -> Outcome {
    let viewport_height = ui.available_height();
    let output = ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let available = ui.available_width();
            let width = available.min(CONTENT_MAX_WIDTH);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(((available - width) / 2.0).max(0.0));
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(width);
                        content(ui, viewport_height);
                    },
                );
            });
        });
    Outcome {
        overflows: output.content_size.y > output.inner_rect.height() + 0.5,
        apply: false,
    }
}

/// What a screen reports back to the shell after drawing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The content is taller than the window, so the page scrolls. Screens are
    /// meant to fit without scrolling at common desktop sizes.
    pub overflows: bool,
    /// The user asked to send the current document to the keyboard now.
    pub apply: bool,
}
