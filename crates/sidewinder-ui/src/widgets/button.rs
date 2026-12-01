// SPDX-License-Identifier: GPL-2.0-or-later
use egui::{
    Align2, CornerRadius, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, WidgetType,
};

use super::paint_focus;
use crate::theme::tokens::{radius, size, space};
use crate::theme::{color, palette, semibold};

/// The one main action of a group. It carries the accent fill and the accent's
/// readable ink, and has hover, pressed and focus states.
pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    let p = palette(ui.ctx());
    let font = semibold(size::BODY);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color(p.on_accent));
    let desired = Vec2::new(galley.size().x + space::XL * 2.0, 36.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), text));

    let fill = if !ui.is_enabled() {
        p.border
    } else if response.is_pointer_button_down_on() {
        p.accent_active
    } else if response.hovered() {
        p.accent_hover
    } else {
        p.accent
    };
    let ink = if ui.is_enabled() {
        p.on_accent
    } else {
        p.text_disabled
    };
    let corner = f32::from(radius::CONTROL);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(radius::CONTROL), color(fill));
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(radius::CONTROL),
        Stroke::new(1.0, color(p.accent_active)),
        StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, color(ink));
    if response.has_focus() {
        paint_focus(ui, rect, corner);
    }
    response
}

/// Shortcut text for a tooltip, in the platform's wording.
#[must_use]
pub fn shortcut_hint(ctx: &egui::Context, shortcut: &egui::KeyboardShortcut) -> String {
    ctx.format_shortcut(shortcut)
}
