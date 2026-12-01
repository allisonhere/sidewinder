// SPDX-License-Identifier: GPL-2.0-or-later
use std::fmt::Debug;
use std::hash::Hash;

use egui::{
    Align, CornerRadius, Layout, RichText, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, Vec2,
    WidgetInfo, WidgetType,
};
use sidewinder_core::Rgb;

use super::paint_focus;
use crate::theme::tokens::{size, space};
use crate::theme::{color, palette};

const SWATCH: f32 = 28.0;

/// A colour choice: one-click presets plus a hex field for any colour.
/// Returns true when the colour changed.
pub fn colour_field(
    ui: &mut Ui,
    id_salt: impl Hash + Debug,
    value: &mut Rgb,
    presets: &[Rgb],
) -> bool {
    colour_field_named(ui, id_salt, "", value, presets)
}

/// [`colour_field`] for a screen with more than one colour choice: each swatch
/// is announced as `"<name> <hex>"` (for example "Paint colour #ff375f") so
/// assistive technology can tell the groups apart.
pub fn colour_field_named(
    ui: &mut Ui,
    id_salt: impl Hash + Debug,
    name: &str,
    value: &mut Rgb,
    presets: &[Rgb],
) -> bool {
    ui.push_id(id_salt, |ui| {
        let p = palette(ui.ctx());
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(space::SM);
            for &preset in presets {
                let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::click());
                let selected = preset == *value;
                response.widget_info(|| {
                    WidgetInfo::selected(
                        WidgetType::RadioButton,
                        ui.is_enabled(),
                        selected,
                        if name.is_empty() {
                            preset.to_string()
                        } else {
                            format!("{name} {preset}")
                        },
                    )
                });
                if response.clicked() {
                    *value = preset;
                    changed = true;
                }
                let radius = SWATCH / 2.0 - if response.hovered() { 0.0 } else { 1.0 };
                ui.painter()
                    .add(Shape::circle_filled(rect.center(), radius, color(preset)));
                ui.painter().add(Shape::circle_stroke(
                    rect.center(),
                    radius,
                    Stroke::new(1.0, color(p.border_strong)),
                ));
                if selected {
                    // A ring with a gap: the selection is a shape, not just a colour.
                    ui.painter().add(Shape::circle_stroke(
                        rect.center(),
                        SWATCH / 2.0 + 3.0,
                        Stroke::new(2.0, color(p.accent_fg)),
                    ));
                }
                if response.has_focus() {
                    paint_focus(ui, rect.expand(3.0), SWATCH / 2.0);
                }
                response.on_hover_text(preset.to_string());
            }
            changed |= hex_edit(ui, value);
        });
        changed
    })
    .inner
}

/// The `#rrggbb` text box. Keeps the text being typed while it is not yet a
/// valid colour, and follows outside changes while it is not being edited.
fn hex_edit(ui: &mut Ui, value: &mut Rgb) -> bool {
    let p = palette(ui.ctx());
    let id = ui.id().with("hex");
    let canonical = value.to_string();
    let mut text = ui
        .data(|data| data.get_temp::<String>(id))
        .unwrap_or_else(|| canonical.clone());
    let editing = ui.memory(|memory| memory.has_focus(id));
    if !editing {
        text.clone_from(&canonical);
    }
    let valid = text.parse::<Rgb>().is_ok();
    let edit = TextEdit::singleline(&mut text)
        .id(id)
        .desired_width(84.0)
        .font(egui::TextStyle::Monospace)
        .hint_text("#rrggbb")
        .margin(Vec2::new(space::SM, 6.0));
    let mut response = ui.add(edit);
    let mut changed = false;
    if response.changed()
        && let Ok(parsed) = text.parse::<Rgb>()
    {
        *value = parsed;
        changed = true;
        response.mark_changed();
    }
    if !valid && !text.is_empty() {
        ui.painter().rect_stroke(
            response.rect,
            CornerRadius::same(crate::theme::tokens::radius::CONTROL),
            Stroke::new(1.5, color(p.error)),
            StrokeKind::Outside,
        );
    }
    ui.data_mut(|data| data.insert_temp(id, text));
    if !valid && editing {
        // Say what is wrong where the user is looking.
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), 0.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(
                    RichText::new("Use six hex digits, like #00aaff")
                        .size(size::CAPTION)
                        .color(color(p.error)),
                );
            },
        );
    }
    changed
}
