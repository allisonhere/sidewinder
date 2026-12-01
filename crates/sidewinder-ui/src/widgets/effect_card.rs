// SPDX-License-Identifier: GPL-2.0-or-later
use egui::{
    Align2, CornerRadius, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    WidgetType,
};
use sidewinder_core::Rgb;

use super::paint_focus;
use crate::theme::tokens::{radius, size, space};
use crate::theme::{color, palette, semibold};
use sidewinder_engine::Effect;

/// Card heights: compact (name and colour strip) and roomy (adds the blurb).
const COMPACT_HEIGHT: f32 = 64.0;
const ROOMY_HEIGHT: f32 = 96.0;

/// A selectable effect: its name above a strip of the colours it produces.
/// The selected card has an accent outline and a check mark, so it does not
/// rely on colour alone.
pub fn effect_card(
    ui: &mut Ui,
    width: f32,
    effect: &dyn Effect,
    selected: bool,
    stops: &[Rgb],
    roomy: bool,
) -> Response {
    let p = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width, if roomy { ROOMY_HEIGHT } else { COMPACT_HEIGHT }),
        Sense::click(),
    );
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::RadioButton,
            ui.is_enabled(),
            selected,
            effect.name(),
        )
    });

    let corner = CornerRadius::same(radius::CARD);
    let fill = if selected {
        p.accent_subtle
    } else if response.is_pointer_button_down_on() {
        p.pressed
    } else if response.hovered() {
        p.hover
    } else {
        p.raised
    };
    let painter = ui.painter();
    painter.rect_filled(rect, corner, color(fill));
    let outline = if selected {
        Stroke::new(2.0, color(p.accent_fg))
    } else {
        Stroke::new(
            1.0,
            color(if response.hovered() {
                p.border_strong
            } else {
                p.border
            }),
        )
    };
    painter.rect_stroke(rect, corner, outline, StrokeKind::Inside);

    let inner = rect.shrink(space::MD);
    painter.text(
        inner.left_top(),
        Align2::LEFT_TOP,
        effect.name(),
        semibold(size::BODY),
        color(p.text),
    );
    if roomy {
        let galley = painter.layout(
            effect.blurb().to_owned(),
            egui::FontId::proportional(size::CAPTION),
            color(p.text_muted),
            inner.width(),
        );
        painter.galley(
            inner.left_top() + Vec2::new(0.0, 22.0),
            galley,
            color(p.text_muted),
        );
    }
    if selected {
        let c = Pos2::new(inner.right() - 6.0, inner.top() + 8.0);
        let tick = Stroke::new(2.0, color(p.accent_fg));
        painter.line_segment([c + Vec2::new(-5.0, 0.5), c + Vec2::new(-1.5, 4.0)], tick);
        painter.line_segment([c + Vec2::new(-1.5, 4.0), c + Vec2::new(5.5, -4.0)], tick);
    }

    // Colour strip along the bottom edge.
    let strip = Rect::from_min_size(
        Pos2::new(inner.left(), inner.bottom() - 8.0),
        Vec2::new(inner.width(), 8.0),
    );
    let step = strip.width() / stops.len().max(1) as f32;
    let last = stops.len().saturating_sub(1);
    for (i, stop) in stops.iter().enumerate() {
        let segment = Rect::from_min_size(
            Pos2::new(strip.left() + step * i as f32, strip.top()),
            Vec2::new(step + 0.5, strip.height()),
        );
        let round = |edge: bool| if edge { 4 } else { 0 };
        let shape = CornerRadius {
            nw: round(i == 0),
            sw: round(i == 0),
            ne: round(i == last),
            se: round(i == last),
        };
        painter.rect_filled(segment, shape, color(*stop));
    }
    if response.has_focus() {
        paint_focus(ui, rect, f32::from(radius::CARD));
    }
    response
}
