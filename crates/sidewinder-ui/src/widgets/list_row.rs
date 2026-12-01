// SPDX-License-Identifier: GPL-2.0-or-later
use std::fmt::Debug;
use std::hash::Hash;

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    WidgetType,
};
use sidewinder_core::Rgb;

use super::paint_focus;
use crate::theme::tokens::{radius, size, space};
use crate::theme::{color, palette, semibold};

/// Height of a [`list_row`].
pub const LIST_ROW_HEIGHT: f32 = 56.0;
const STRIP_WIDTH: f32 = 64.0;
const STRIP_HEIGHT: f32 = 6.0;

/// One row of a single-choice list: a bold name over a muted detail line, a
/// strip of colours bottom right and an optional tag (such as "Active") top
/// right. The chosen row has a tint, an outline and a bar on its left edge, so
/// the choice is a shape and not only a colour. Only the chosen row takes part
/// in Tab order (arrow keys move between rows), as in a list box; the caller
/// handles those keys. Accessible as a radio button named `name` whose value is
/// `detail`.
pub fn list_row(
    ui: &mut Ui,
    id_salt: impl Hash + Debug,
    name: &str,
    detail: &str,
    stops: &[Rgb],
    tag: Option<&str>,
    selected: bool,
) -> Response {
    let p = palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), LIST_ROW_HEIGHT),
        Sense::hover(),
    );
    let sense = if selected {
        Sense::click()
    } else {
        Sense::CLICK
    };
    let response = ui.interact(rect, ui.id().with(id_salt), sense);
    response.widget_info(|| {
        let mut info =
            WidgetInfo::selected(WidgetType::RadioButton, ui.is_enabled(), selected, name);
        info.current_text_value = Some(match tag {
            Some(tag) => format!("{detail}, {tag}"),
            None => detail.to_owned(),
        });
        info
    });

    let corner = CornerRadius::same(radius::CONTROL);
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
        Stroke::new(1.5, color(p.accent_fg))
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
    if selected {
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() + 3.0, rect.top() + space::SM),
            Vec2::new(3.0, rect.height() - space::SM * 2.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), color(p.accent_fg));
    }

    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + space::LG, rect.top() + space::MD),
        Pos2::new(rect.right() - space::MD, rect.bottom() - space::MD),
    );

    // The tag first, so the name can stop short of it.
    let mut name_width = inner.width();
    if let Some(tag) = tag {
        let width = paint_tag(ui, Pos2::new(inner.right(), inner.top() - 1.0), tag);
        name_width -= width + space::SM;
    }
    let name_galley = truncated(ui, name, semibold(size::BODY), color(p.text), name_width);
    ui.painter()
        .galley(inner.left_top(), name_galley, color(p.text));
    let detail_width = (inner.width() - STRIP_WIDTH - space::MD).max(0.0);
    let detail_galley = truncated(
        ui,
        detail,
        FontId::proportional(size::CAPTION),
        color(p.text_muted),
        detail_width,
    );
    let detail_top = inner.bottom() - detail_galley.size().y;
    ui.painter().galley(
        Pos2::new(inner.left(), detail_top),
        detail_galley,
        color(p.text_muted),
    );

    // Colour strip, level with the detail line.
    let strip = Rect::from_min_size(
        Pos2::new(
            inner.right() - STRIP_WIDTH,
            inner.bottom() - STRIP_HEIGHT - 2.0,
        ),
        Vec2::new(STRIP_WIDTH, STRIP_HEIGHT),
    );
    let step = strip.width() / stops.len().max(1) as f32;
    let last = stops.len().saturating_sub(1);
    for (i, stop) in stops.iter().enumerate() {
        let segment = Rect::from_min_size(
            Pos2::new(strip.left() + step * i as f32, strip.top()),
            Vec2::new(step + 0.5, strip.height()),
        );
        let round = |edge: bool| if edge { 3 } else { 0 };
        let shape = CornerRadius {
            nw: round(i == 0),
            sw: round(i == 0),
            ne: round(i == last),
            se: round(i == last),
        };
        ui.painter().rect_filled(segment, shape, color(*stop));
    }
    if response.has_focus() {
        paint_focus(ui, rect, f32::from(radius::CONTROL));
    }
    response
}

/// Single-line text cut with an ellipsis at `width`.
fn truncated(
    ui: &Ui,
    text: &str,
    font: FontId,
    ink: egui::Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let job = LayoutJob::simple(text.to_owned(), font, ink, f32::INFINITY);
    let job = LayoutJob {
        wrap: TextWrapping::truncate_at_width(width.max(0.0)),
        ..job
    };
    ui.painter().layout_job(job)
}

/// A small outlined tag with a check mark and a word, such as "Active". The
/// word and the check carry the meaning; the green only supports them.
/// Right-aligned tag at `right_top`; returns its width.
pub(super) fn paint_tag(ui: &Ui, right_top: Pos2, text: &str) -> f32 {
    let p = palette(ui.ctx());
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(text.to_owned(), semibold(size::CAPTION), color(p.success));
    let tag_size = tag_size(galley.size());
    let rect = Rect::from_min_size(Pos2::new(right_top.x - tag_size.x, right_top.y), tag_size);
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius::CONTROL),
        Stroke::new(1.0, color(p.success)),
        StrokeKind::Inside,
    );
    let c = Pos2::new(rect.left() + 10.0, rect.center().y + 0.5);
    let tick = Stroke::new(1.5, color(p.success));
    painter.line_segment([c + Vec2::new(-3.0, 0.0), c + Vec2::new(-1.0, 2.5)], tick);
    painter.line_segment([c + Vec2::new(-1.0, 2.5), c + Vec2::new(3.5, -2.5)], tick);
    painter.galley(
        Pos2::new(rect.left() + 17.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color(p.success),
    );
    tag_size.x
}

fn tag_size(text: Vec2) -> Vec2 {
    Vec2::new(text.x + 22.0, text.y + 2.0)
}

/// An outlined "Active"-style tag in the flow of a layout, accessible as a
/// label.
pub fn status_tag(ui: &mut Ui, text: &str) -> Response {
    let font = semibold(size::CAPTION);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(tag_size(galley.size()), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, text));
    paint_tag(ui, rect.right_top(), text);
    response
}
