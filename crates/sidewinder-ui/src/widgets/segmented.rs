// SPDX-License-Identifier: GPL-2.0-or-later
use std::fmt::Debug;
use std::hash::Hash;

use egui::{
    Align2, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, WidgetType,
};

use super::paint_focus;
use crate::theme::tokens::{radius, size, space};
use crate::theme::{color, palette, semibold};

/// A row of mutually exclusive options. The chosen option has a raised
/// background and a bold label; text and shape, not colour alone, show the
/// state. Returns true when the value changed.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: impl Hash + Debug,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    ui.push_id(id_salt, |ui| {
        let p = palette(ui.ctx());
        let regular = egui::FontId::proportional(size::BODY);
        let bold = semibold(size::BODY);
        // Size every segment for its bold label so selecting does not shift the row.
        let widths: Vec<f32> = options
            .iter()
            .map(|(_, label)| {
                ui.painter()
                    .layout_no_wrap((*label).to_owned(), bold.clone(), color(p.text))
                    .size()
                    .x
                    + space::LG * 2.0
            })
            .collect();
        let height = 32.0;
        let inset = 4.0;
        let total = Vec2::new(
            widths.iter().sum::<f32>() + inset * 2.0,
            height + inset * 2.0,
        );
        let (outer, _) = ui.allocate_exact_size(total, Sense::hover());
        let outer_corner = CornerRadius::same(radius::CONTROL + 3);
        ui.painter().rect_filled(
            outer,
            outer_corner,
            color(if p.dark { p.bg } else { p.surface }),
        );
        ui.painter().rect_stroke(
            outer,
            outer_corner,
            Stroke::new(1.0, color(p.border_strong)),
            StrokeKind::Inside,
        );

        let mut changed = false;
        let mut x = outer.left() + inset;
        for (index, ((option, label), width)) in options.iter().zip(&widths).enumerate() {
            let rect = Rect::from_min_size(
                egui::Pos2::new(x, outer.top() + inset),
                Vec2::new(*width, height),
            );
            x += width;
            let response = ui.interact(rect, ui.id().with(index), Sense::click());
            let selected = *value == *option;
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::RadioButton, ui.is_enabled(), selected, *label)
            });
            if response.clicked() && !selected {
                *value = *option;
                changed = true;
            }
            let inner = CornerRadius::same(radius::CONTROL);
            if selected {
                ui.painter().rect_filled(rect, inner, color(p.raised));
                ui.painter().rect_stroke(
                    rect,
                    inner,
                    Stroke::new(1.5, color(p.accent_fg)),
                    StrokeKind::Inside,
                );
            } else if response.hovered() {
                ui.painter().rect_filled(rect, inner, color(p.hover));
            }
            let font = if selected {
                bold.clone()
            } else {
                regular.clone()
            };
            let ink = if selected { p.text } else { p.text_muted };
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                font,
                color(ink),
            );
            if response.has_focus() {
                paint_focus(ui, rect, f32::from(radius::CONTROL));
            }
        }
        changed
    })
    .inner
}
