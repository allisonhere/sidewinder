// SPDX-License-Identifier: GPL-2.0-or-later
use egui::{
    Align2, CornerRadius, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    WidgetType,
};

use super::paint_focus;
use crate::theme::tokens::{radius, size, space};
use crate::theme::{color, palette, semibold};

/// A row in the navigation rail. The current page has a tinted background, a
/// bar on its left edge and a bold label.
pub fn nav_item(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let p = palette(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            label,
        )
    });

    let corner = CornerRadius::same(radius::CONTROL);
    let fill = if selected {
        Some(p.accent_subtle)
    } else if response.is_pointer_button_down_on() {
        Some(p.pressed)
    } else if response.hovered() {
        Some(p.hover)
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, corner, color(fill));
    }
    if selected {
        let bar = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + 8.0),
            Vec2::new(3.0, rect.height() - 16.0),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), color(p.accent_fg));
        ui.painter().rect_stroke(
            rect,
            corner,
            Stroke::new(1.0, color(p.border)),
            StrokeKind::Inside,
        );
    }
    let (font, ink) = if selected {
        (semibold(size::BODY), p.text)
    } else {
        (egui::FontId::proportional(size::BODY), p.text_muted)
    };
    ui.painter().text(
        Pos2::new(rect.left() + space::LG, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        color(ink),
    );
    if response.has_focus() {
        paint_focus(ui, rect, f32::from(radius::CONTROL));
    }
    response
}
