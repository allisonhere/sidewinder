// SPDX-License-Identifier: GPL-2.0-or-later
use egui::{
    Align2, CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, WidgetType,
};
use sidewinder_core::{DeviceDef, KeyRect, Rgb, Side};

use crate::model::{Document, EffectId, info};
use crate::preview::{key_colour, underglow_colour};

use crate::theme::oklab::{contrast, mix};
use crate::theme::tokens::{size, space};
use crate::theme::{color, palette};

/// What to draw on the keyboard.
pub struct KeyboardPreview<'a> {
    /// The keyboard model.
    pub device: &'a DeviceDef,
    /// Colour of each key.
    pub key_colour: &'a dyn Fn(&KeyRect<'_>) -> Rgb,
    /// Colour of each underglow LED.
    pub underglow_colour: &'a dyn Fn(Side, u8) -> Rgb,
    /// 0..1. Dims lit keys so the preview shows the chosen brightness.
    pub brightness: f32,
    /// Spoken description of the preview.
    pub description: String,
    /// Largest key size in points; sets how big the keyboard may grow.
    pub max_unit: f32,
}

const STRIP_HEIGHT: f32 = 6.0;
/// Smallest legend size worth drawing.
const MIN_LEGEND: f32 = 8.0;

/// Draw the keyboard as the device definition lays it out. Keys sit on a grid
/// of whole pixels so edges stay crisp.
pub fn keyboard_preview(ui: &mut Ui, preview: &KeyboardPreview<'_>) -> Response {
    keyboard_canvas(ui, preview, &CanvasOptions::default()).response
}

/// How the keyboard reacts to the pointer and keyboard.
pub struct CanvasOptions {
    /// What the keyboard area senses. `Sense::hover()` for a plain preview;
    /// `Sense::click_and_drag().union(Sense::focusable_noninteractive())` style
    /// senses make it an editing surface.
    pub sense: Sense,
    /// A key to ring as the keyboard cursor (matrix row and column).
    pub marker: Option<(u8, u8)>,
    /// Show the key name as a tooltip under the pointer.
    pub tooltip: bool,
}

impl Default for CanvasOptions {
    fn default() -> Self {
        Self {
            sense: Sense::hover(),
            marker: None,
            tooltip: true,
        }
    }
}

/// The key under the pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoveredKey {
    /// Matrix row of the key's LED.
    pub row: u8,
    /// Matrix column of the key's LED.
    pub col: u8,
    /// Full key name, for example `Left Shift`.
    pub name: String,
}

/// What [`keyboard_canvas`] drew and what the pointer is over.
pub struct KeyboardOutput {
    /// The response for the whole keyboard area.
    pub response: Response,
    /// The key under the pointer, if any (also while dragging).
    pub hovered: Option<HoveredKey>,
    /// Where the keys were drawn, for hit-testing other positions.
    pub geometry: CanvasGeometry,
}

/// Where [`keyboard_canvas`] placed the keys.
#[derive(Debug, Clone, Copy)]
pub struct CanvasGeometry {
    origin: Pos2,
    unit: f32,
    gap: f32,
}

impl CanvasGeometry {
    /// The key drawn at `pos`, if any. Lets an editor follow a fast drag by
    /// testing points between two frames, not only where the pointer ended up.
    #[must_use]
    pub fn key_at(&self, device: &DeviceDef, pos: Pos2) -> Option<HoveredKey> {
        device.key_rects().find_map(|rect| {
            let frame = key_frame(self.origin, self.unit, self.gap, &rect);
            frame.contains(pos).then(|| HoveredKey {
                row: rect.row,
                col: rect.key.col,
                name: key_name(&rect.key.openrgb),
            })
        })
    }

    /// Key size in points, which sets a sensible step for sampling a drag.
    #[must_use]
    pub fn unit(&self) -> f32 {
        self.unit
    }
}

fn key_frame(origin: Pos2, unit: f32, gap: f32, rect: &KeyRect<'_>) -> Rect {
    Rect::from_min_size(
        origin + Vec2::new(rect.x * unit, rect.y * unit),
        Vec2::new(rect.w * unit, unit),
    )
    .shrink(gap / 2.0)
}

/// Like [`keyboard_preview`], and also reports the key under the pointer and
/// can draw a keyboard cursor, so screens can build editors on top of it.
pub fn keyboard_canvas(
    ui: &mut Ui,
    preview: &KeyboardPreview<'_>,
    options: &CanvasOptions,
) -> KeyboardOutput {
    let p = palette(ui.ctx());
    let (extent_w, extent_h) = preview.device.layout_extent();
    let unit = (ui.available_width() / extent_w)
        .min(preview.max_unit)
        .floor()
        .max(8.0);
    let gap = (unit * 0.08).max(2.0);
    let strips_height = space::LG + STRIP_HEIGHT + space::XS + 16.0;
    let total = Vec2::new(extent_w * unit, extent_h * unit + strips_height);
    let (area, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), total.y), options.sense);
    response
        .widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, preview.description.clone()));
    let origin = Pos2::new((area.center().x - total.x / 2.0).round(), area.top());

    let cap = if p.dark {
        mix(p.raised, p.bg, 0.5)
    } else {
        p.hover
    };
    let lit_share = 0.30 + 0.70 * preview.brightness.clamp(0.0, 1.0);
    let legend = FontId::proportional((unit * 0.3).clamp(11.0, size::SUBTITLE - 2.0));
    let pointer = response
        .interact_pointer_pos()
        .or_else(|| response.hover_pos());
    let mut hovered: Option<HoveredKey> = None;
    let painter = ui.painter();
    let radius = CornerRadius::same((unit * 0.14).round().clamp(3.0, 8.0) as u8);

    for rect in preview.device.key_rects() {
        let frame = key_frame(origin, unit, gap, &rect);
        let led = (preview.key_colour)(&rect);
        let fill = mix(cap, led, lit_share);
        if lit_share > 0.6 {
            // A faint halo: backlit keys bleed light into the gaps.
            let halo = color(led).gamma_multiply(0.12 * lit_share);
            painter.rect_filled(frame.expand(gap * 0.6), radius, halo);
        }
        painter.rect_filled(frame, radius, color(fill));
        painter.rect_stroke(
            frame,
            radius,
            Stroke::new(1.0, color(mix(fill, Rgb::BLACK, 0.28))),
            StrokeKind::Inside,
        );
        let ink = if contrast(Rgb::WHITE, fill) >= contrast(Rgb::new(0x10, 0x12, 0x16), fill) {
            Rgb::WHITE
        } else {
            Rgb::new(0x10, 0x12, 0x16)
        };
        // Shrink a legend that does not fit; drop it below a readable size (the
        // tooltip still names the key).
        let galley = painter.layout_no_wrap(rect.key.label.clone(), legend.clone(), color(ink));
        let room = frame.width() - 4.0;
        let fit = (room / galley.size().x).min(1.0);
        if legend.size * fit >= MIN_LEGEND {
            let font = FontId::proportional(legend.size * fit);
            painter.text(
                frame.center(),
                Align2::CENTER_CENTER,
                &rect.key.label,
                font,
                color(ink),
            );
        }
        if pointer.is_some_and(|at| frame.contains(at)) {
            painter.rect_stroke(
                frame,
                radius,
                Stroke::new(2.0, color(p.focus)),
                StrokeKind::Outside,
            );
            hovered = Some(HoveredKey {
                row: rect.row,
                col: rect.key.col,
                name: key_name(&rect.key.openrgb),
            });
        }
        if options.marker == Some((rect.row, rect.key.col)) {
            painter.rect_stroke(
                frame.expand(1.0),
                radius,
                Stroke::new(2.0, color(p.focus)),
                StrokeKind::Outside,
            );
        }
    }

    // Underglow: real LEDs, but their physical placement is unknown, so each
    // strip is drawn as a schematic row in index order.
    let strip_y = origin.y + extent_h * unit + space::LG;
    let segment = (unit * 0.7).floor();
    let caption = FontId::proportional(size::CAPTION);
    for side in [Side::Left, Side::Right] {
        let mut indices: Vec<u8> = preview
            .device
            .underglow
            .iter()
            .filter(|led| led.side == side)
            .map(|led| led.index)
            .collect();
        indices.sort_unstable();
        let width = indices.len() as f32 * (segment + 4.0) - 4.0;
        let left = match side {
            Side::Left => origin.x,
            Side::Right => origin.x + total.x - width,
        };
        for (n, index) in indices.iter().enumerate() {
            let seg = Rect::from_min_size(
                Pos2::new(left + n as f32 * (segment + 4.0), strip_y),
                Vec2::new(segment, STRIP_HEIGHT),
            );
            let fill = mix(cap, (preview.underglow_colour)(side, *index), lit_share);
            painter.rect_filled(seg, CornerRadius::same(3), color(fill));
        }
        let (anchor, align) = match side {
            Side::Left => (
                Pos2::new(left, strip_y + STRIP_HEIGHT + space::XS),
                Align2::LEFT_TOP,
            ),
            Side::Right => (
                Pos2::new(left + width, strip_y + STRIP_HEIGHT + space::XS),
                Align2::RIGHT_TOP,
            ),
        };
        let label = if side == Side::Left {
            "Left underglow"
        } else {
            "Right underglow"
        };
        painter.text(anchor, align, label, caption.clone(), color(p.text_muted));
    }

    let response = match (&hovered, options.tooltip) {
        (Some(key), true) => response.on_hover_text(key.name.clone()),
        _ => response,
    };
    KeyboardOutput {
        response,
        hovered,
        geometry: CanvasGeometry { origin, unit, gap },
    }
}

/// `Key: Left Shift` -> `Left Shift`.
fn key_name(openrgb: &str) -> String {
    openrgb.strip_prefix("Key: ").unwrap_or(openrgb).to_owned()
}

/// Draw a whole document as the keyboard would show it: the effect's colours,
/// the painted keys for "Custom keys", and custom underglow where the effect
/// allows it. Used by the Lighting screen and anywhere a document is shown
/// (profiles, for example).
pub fn document_preview(
    ui: &mut Ui,
    device: &DeviceDef,
    doc: &Document,
    max_unit: f32,
) -> Response {
    let state = doc.lighting;
    let width = device.layout_extent().0;
    let preview = KeyboardPreview {
        device,
        key_colour: &|rect| {
            if state.effect == EffectId::Direct {
                return doc.matrix.colour(rect.row, rect.key.col);
            }
            let x = (rect.x + rect.w / 2.0) / width;
            key_colour(&state, rect.row, rect.key.col, x, &rect.key.label)
        },
        underglow_colour: &|side, index| {
            if state.effect.combines_with_lightbar() {
                if let Some(&custom) = doc.lightbar.custom.get(&(side, index)) {
                    return custom;
                }
                if state.effect == EffectId::Direct {
                    return doc.matrix.base;
                }
            }
            underglow_colour(&state, side, index)
        },
        brightness: f32::from(state.brightness) / 100.0,
        description: format!(
            "Keyboard preview: {}, {}% brightness",
            info(state.effect).name,
            state.brightness
        ),
        max_unit,
    };
    keyboard_preview(ui, &preview)
}

#[cfg(test)]
mod tests {
    use super::key_name;

    #[test]
    fn key_names_drop_the_openrgb_prefix() {
        assert_eq!(key_name("Key: Left Shift"), "Left Shift");
        assert_eq!(key_name("Left Underglow 0"), "Left Underglow 0");
    }
}
