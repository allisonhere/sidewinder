// SPDX-License-Identifier: GPL-2.0-or-later
use std::fmt::Debug;
use std::hash::Hash;
use std::ops::RangeInclusive;

use egui::{
    CornerRadius, EventFilter, Key, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2,
    WidgetInfo,
};

use super::paint_focus;
use crate::theme::{color, palette};

const TRACK_HEIGHT: f32 = 6.0;
const THUMB_RADIUS: f32 = 9.0;

/// A horizontal slider over whole numbers.
///
/// With `floor`, values below it cannot be chosen. The unavailable part of the
/// track is hatched and the limit is marked with a tick, so the limit is
/// visible before the user runs into it. Keyboard: arrows +-1, Shift+arrows or
/// Page keys +-10, Home/End jump to the ends of the allowed range.
pub fn slider(
    ui: &mut Ui,
    id_salt: impl Hash + Debug,
    value: &mut f32,
    range: RangeInclusive<f32>,
    floor: Option<f32>,
    name: &str,
) -> Response {
    ui.push_id(id_salt, |ui| slider_body(ui, value, range, floor, name))
        .inner
}

fn slider_body(
    ui: &mut Ui,
    value: &mut f32,
    range: RangeInclusive<f32>,
    floor: Option<f32>,
    name: &str,
) -> Response {
    let p = palette(ui.ctx());
    let (min, max) = (*range.start(), *range.end());
    let lowest = floor.unwrap_or(min).clamp(min, max);

    let size = Vec2::new(ui.available_width(), THUMB_RADIUS * 2.0 + 10.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let response_id = response.id;

    let track = Rect::from_min_max(
        Pos2::new(
            rect.left() + THUMB_RADIUS,
            rect.center().y - TRACK_HEIGHT / 2.0,
        ),
        Pos2::new(
            rect.right() - THUMB_RADIUS,
            rect.center().y + TRACK_HEIGHT / 2.0,
        ),
    );
    let to_x = |v: f32| track.left() + (v - min) / (max - min) * track.width();

    // Pointer input.
    if (response.dragged() || response.clicked() || response.is_pointer_button_down_on())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let raw = min + (pointer.x - track.left()) / track.width() * (max - min);
        let next = raw.round().clamp(lowest, max);
        if (next - *value).abs() > f32::EPSILON {
            *value = next;
            response.mark_changed();
        }
    }

    // Keyboard input.
    if response.has_focus() {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                response_id,
                EventFilter {
                    horizontal_arrows: true,
                    ..EventFilter::default()
                },
            );
        });
        let step = ui.input(|input| {
            let big = if input.modifiers.shift { 10.0 } else { 1.0 };
            let mut delta = 0.0;
            if input.key_pressed(Key::ArrowRight) || input.key_pressed(Key::ArrowUp) {
                delta += big;
            }
            if input.key_pressed(Key::ArrowLeft) || input.key_pressed(Key::ArrowDown) {
                delta -= big;
            }
            if input.key_pressed(Key::PageUp) {
                delta += 10.0;
            }
            if input.key_pressed(Key::PageDown) {
                delta -= 10.0;
            }
            delta
        });
        let jump = ui.input(|input| (input.key_pressed(Key::Home), input.key_pressed(Key::End)));
        let next = match jump {
            (true, _) => lowest,
            (_, true) => max,
            _ => (*value + step).clamp(lowest, max),
        };
        if (next - *value).abs() > f32::EPSILON {
            *value = next;
            response.mark_changed();
        }
    }

    response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), f64::from(*value), name));

    // Painting.
    let painter = ui.painter();
    let corner = CornerRadius::same((TRACK_HEIGHT / 2.0) as u8);
    painter.rect_filled(track, corner, color(p.pressed));
    if lowest > min {
        let zone = Rect::from_min_max(track.min, Pos2::new(to_x(lowest), track.max.y));
        let hatch = painter.with_clip_rect(zone);
        let mut x = zone.left() - TRACK_HEIGHT;
        while x < zone.right() {
            hatch.line_segment(
                [
                    Pos2::new(x, zone.bottom()),
                    Pos2::new(x + TRACK_HEIGHT, zone.top()),
                ],
                Stroke::new(1.0, color(p.text_disabled)),
            );
            x += 4.0;
        }
        painter.line_segment(
            [
                Pos2::new(to_x(lowest), rect.center().y - 7.0),
                Pos2::new(to_x(lowest), rect.center().y + 7.0),
            ],
            Stroke::new(1.5, color(p.border_strong)),
        );
    }
    let thumb_x = to_x(value.clamp(min, max));
    let fill = Rect::from_min_max(
        Pos2::new(to_x(lowest), track.min.y),
        Pos2::new(thumb_x, track.max.y),
    );
    if fill.width() > 0.0 {
        painter.rect_filled(fill, corner, color(p.accent_fg));
    }
    let centre = Pos2::new(thumb_x, rect.center().y);
    let radius = if response.hovered() || response.dragged() {
        THUMB_RADIUS + 1.0
    } else {
        THUMB_RADIUS
    };
    painter.add(Shape::circle_filled(
        centre,
        radius,
        color(if response.dragged() {
            p.pressed
        } else {
            p.raised
        }),
    ));
    painter.add(Shape::circle_stroke(
        centre,
        radius - 1.0,
        Stroke::new(2.0, color(p.accent_fg)),
    ));
    if response.has_focus() {
        paint_focus(
            ui,
            Rect::from_center_size(centre, Vec2::splat(radius * 2.0)),
            radius,
        );
    }
    response
}
