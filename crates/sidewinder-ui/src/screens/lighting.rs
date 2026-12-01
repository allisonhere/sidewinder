// SPDX-License-Identifier: GPL-2.0-or-later
//! The Lighting screen: a live preview of the keyboard, the effect list and
//! the controls for the chosen effect.

use egui::{Align, Layout, RichText, TextStyle, Ui, Vec2};
use sidewinder_core::DeviceDef;

use crate::model::{
    COLOUR_PRESETS, Colours, Direction, EFFECTS, EffectId, EffectKind, LightingState,
    MIN_BRIGHTNESS, info,
};
use crate::preview::{card_stops, key_colour, underglow_colour};
use crate::theme::tokens::{size, space};
use crate::theme::{color, palette};
use crate::widgets::{
    KeyboardPreview, card, colour_field, effect_card, keyboard_preview, section_label, segmented,
    slider,
};

const CONTENT_MAX_WIDTH: f32 = 1240.0;
/// From this content width the inspector sits in its own column beside the
/// preview and effects, so every control is visible without scrolling.
const WIDE_FROM: f32 = 900.0;
/// Below `WIDE_FROM`, effects and inspector share a row from this width.
const TWO_COLUMN_FROM: f32 = 640.0;
const INSPECTOR_WIDTH: f32 = 340.0;
const NARROW_INSPECTOR_WIDTH: f32 = 300.0;
const CARD_MIN_WIDTH: f32 = 168.0;

/// Draw the screen, editing `state`.
pub fn show(ui: &mut Ui, device: &DeviceDef, state: &mut LightingState) {
    egui::ScrollArea::vertical()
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
                        content(ui, device, state);
                    },
                );
            });
        });
}

/// Lay out `add` in a column of exactly `width`.
fn column(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        add(ui);
    });
}

fn content(ui: &mut Ui, device: &DeviceDef, state: &mut LightingState) {
    let p = palette(ui.ctx());
    ui.add_space(space::LG);
    ui.label(
        RichText::new("Lighting")
            .text_style(TextStyle::Heading)
            .color(color(p.text)),
    );
    ui.label(RichText::new("Pick an effect and tune it. The keyboard previews it; nothing is sent until you apply.").size(size::BODY).color(color(p.text_muted)));
    ui.add_space(space::LG);

    let gap = space::LG;
    let available = ui.available_width();
    if available >= WIDE_FROM {
        let left = available - INSPECTOR_WIDTH - gap;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            column(ui, left, |ui| {
                preview(ui, device, state);
                ui.add_space(gap);
                effects(ui, state);
            });
            column(ui, INSPECTOR_WIDTH, |ui| inspector(ui, state));
        });
    } else {
        preview(ui, device, state);
        ui.add_space(gap);
        if available >= TWO_COLUMN_FROM {
            let left = available - NARROW_INSPECTOR_WIDTH - gap;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                column(ui, left, |ui| effects(ui, state));
                column(ui, NARROW_INSPECTOR_WIDTH, |ui| inspector(ui, state));
            });
        } else {
            effects(ui, state);
            ui.add_space(gap);
            inspector(ui, state);
        }
    }
    ui.add_space(space::XL);
}

fn preview(ui: &mut Ui, device: &DeviceDef, state: &LightingState) {
    card(ui, |ui| {
        let snapshot = *state;
        let width = device.layout_extent().0;
        let preview = KeyboardPreview {
            device,
            key_colour: &|rect| {
                let x = (rect.x + rect.w / 2.0) / width;
                key_colour(&snapshot, rect.row, rect.key.col, x, &rect.key.label)
            },
            underglow_colour: &|side, index| underglow_colour(&snapshot, side, index),
            brightness: f32::from(state.brightness) / 100.0,
            description: format!(
                "Keyboard preview: {}, {}% brightness",
                info(state.effect).name,
                state.brightness
            ),
        };
        keyboard_preview(ui, &preview);
    });
}

fn effects(ui: &mut Ui, state: &mut LightingState) {
    section_label(ui, "Effect");
    ui.add_space(space::XS);
    let gap = space::SM;
    let available = ui.available_width();
    let columns = (((available + gap) / (CARD_MIN_WIDTH + gap)).floor() as usize).max(1);
    let width = (available - gap * (columns as f32 - 1.0)) / columns as f32;
    let snapshot = *state;
    for row in EFFECTS.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for effect in row {
                let selected = state.effect == effect.id;
                let stops = card_stops(&snapshot, effect.id);
                if effect_card(ui, width, effect, selected, &stops).clicked() {
                    state.effect = effect.id;
                }
            }
        });
    }
}

fn field_label(ui: &mut Ui, label: &str, value: Option<String>) {
    let p = palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(size::BODY).color(color(p.text)));
        if let Some(value) = value {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(value)
                        .size(size::BODY)
                        .color(color(p.text_muted)),
                );
            });
        }
    });
}

fn caption(ui: &mut Ui, text: &str) {
    let p = palette(ui.ctx());
    ui.label(
        RichText::new(text)
            .size(size::CAPTION)
            .color(color(p.text_muted)),
    );
}

fn inspector(ui: &mut Ui, state: &mut LightingState) {
    let effect = info(state.effect);
    card(ui, |ui| {
        section_label(ui, effect.name);
        caption(ui, effect.blurb);
        caption(
            ui,
            match effect.kind {
                EffectKind::Firmware => "Runs on the keyboard itself.",
                EffectKind::Software => {
                    "Sidewinder computes each frame and streams it to the keyboard."
                }
            },
        );
        ui.add_space(space::LG);

        if effect.id == EffectId::Direct {
            caption(ui, "Key colours are painted in the Matrix tab.");
            ui.add_space(space::LG);
        } else if effect.colours != Colours::None {
            field_label(
                ui,
                if effect.colours == Colours::Two {
                    "First colour"
                } else {
                    "Colour"
                },
                None,
            );
            colour_field(ui, "primary", &mut state.primary, &COLOUR_PRESETS);
            ui.add_space(space::LG);
            if effect.colours == Colours::Two {
                field_label(ui, "Second colour", None);
                colour_field(ui, "secondary", &mut state.secondary, &COLOUR_PRESETS);
                ui.add_space(space::LG);
            }
        }

        field_label(ui, "Brightness", Some(format!("{}%", state.brightness)));
        let mut brightness = f32::from(state.brightness);
        if slider(
            ui,
            "brightness",
            &mut brightness,
            0.0..=100.0,
            Some(f32::from(MIN_BRIGHTNESS)),
            "Brightness",
        )
        .changed()
        {
            state.brightness = brightness.round() as u8;
        }
        caption(
            ui,
            &format!("The lowest setting is {MIN_BRIGHTNESS}% so the keys stay visible."),
        );
        ui.add_space(space::LG);

        if effect.speed {
            field_label(ui, "Speed", Some(format!("{}%", state.speed)));
            let mut speed = f32::from(state.speed);
            if slider(ui, "speed", &mut speed, 1.0..=100.0, None, "Speed").changed() {
                state.speed = speed.round() as u8;
            }
            ui.horizontal(|ui| {
                caption(ui, "Slower");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    caption(ui, "Faster")
                });
            });
            ui.add_space(space::LG);
        }

        if effect.direction {
            field_label(ui, "Direction", None);
            ui.add_space(space::XS);
            segmented(
                ui,
                "direction",
                &mut state.direction,
                &[(Direction::Left, "Left"), (Direction::Right, "Right")],
            );
        }
    });
}
