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
    ChipTone, KeyboardPreview, card, chip, colour_field, effect_card, keyboard_preview,
    section_label, segmented, slider,
};

const CONTENT_MAX_WIDTH: f32 = 1240.0;
/// From this content width the inspector sits in its own column beside the
/// preview and effects, so every control is visible without scrolling.
const WIDE_FROM: f32 = 900.0;
/// Below `WIDE_FROM`, effects and inspector share a row from this width.
const TWO_COLUMN_FROM: f32 = 640.0;
const INSPECTOR_WIDTH: f32 = 340.0;
const NARROW_INSPECTOR_WIDTH: f32 = 300.0;
const CARD_MIN_WIDTH: f32 = 156.0;
const KEY_UNIT: f32 = 44.0;
const KEY_UNIT_ROOMY: f32 = 48.0;
/// From this viewport height (below the bars) there is room to breathe: bigger
/// spacing and effect cards that show their description.
const ROOMY_FROM: f32 = 800.0;

/// Draw the screen, editing `state`. Returns true when the content is taller
/// than the window, so the page scrolls. The layout is meant to fit without
/// scrolling at common desktop sizes (1280x720 and up).
pub fn show(ui: &mut Ui, device: &DeviceDef, state: &mut LightingState) -> bool {
    let viewport_height = ui.available_height();
    let output = egui::ScrollArea::vertical()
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
                        content(ui, device, state, viewport_height);
                    },
                );
            });
        });
    output.content_size.y > output.inner_rect.height() + 0.5
}

/// Lay out `add` in a column of exactly `width`.
fn column(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        add(ui);
    });
}

fn content(ui: &mut Ui, device: &DeviceDef, state: &mut LightingState, viewport_height: f32) {
    let p = palette(ui.ctx());
    ui.add_space(space::LG);
    ui.label(
        RichText::new("Lighting")
            .text_style(TextStyle::Heading)
            .color(color(p.text)),
    );
    ui.add_space(space::LG);

    let roomy = viewport_height >= ROOMY_FROM;
    let gap = if roomy { space::XL } else { space::LG };
    let unit = if roomy { KEY_UNIT_ROOMY } else { KEY_UNIT };
    let available = ui.available_width();
    if available >= WIDE_FROM {
        let left = available - INSPECTOR_WIDTH - gap;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            column(ui, left, |ui| {
                preview(ui, device, state, unit);
                ui.add_space(gap);
                effects(ui, state, roomy);
            });
            column(ui, INSPECTOR_WIDTH, |ui| inspector(ui, state, roomy));
        });
    } else {
        preview(ui, device, state, unit);
        ui.add_space(gap);
        if available >= TWO_COLUMN_FROM {
            let left = available - NARROW_INSPECTOR_WIDTH - gap;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                column(ui, left, |ui| effects(ui, state, roomy));
                column(ui, NARROW_INSPECTOR_WIDTH, |ui| inspector(ui, state, roomy));
            });
        } else {
            effects(ui, state, roomy);
            ui.add_space(gap);
            inspector(ui, state, roomy);
        }
    }
    ui.add_space(space::XL);
}

fn preview(ui: &mut Ui, device: &DeviceDef, state: &LightingState, max_unit: f32) {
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
            max_unit,
        };
        keyboard_preview(ui, &preview);
    });
}

fn effects(ui: &mut Ui, state: &mut LightingState, roomy: bool) {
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
                if effect_card(ui, width, effect, selected, &stops, roomy).clicked() {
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

fn inspector(ui: &mut Ui, state: &mut LightingState, roomy: bool) {
    let effect = info(state.effect);
    let group = if roomy { space::LG } else { space::MD };
    card(ui, |ui| {
        egui::Sides::new().shrink_left().truncate().show(
            ui,
            |ui| section_label(ui, effect.name),
            |ui| {
                let (text, tip) = match effect.kind {
                    EffectKind::Firmware => ("Firmware", "Runs on the keyboard itself."),
                    EffectKind::Software => (
                        "Software",
                        "Sidewinder computes each frame and streams it to the keyboard.",
                    ),
                };
                chip(ui, text, ChipTone::Neutral).on_hover_text(tip);
            },
        );
        caption(ui, effect.blurb);
        ui.add_space(group);

        if effect.id == EffectId::Direct {
            caption(ui, "Key colours are painted in the Matrix tab.");
            ui.add_space(group);
        } else if effect.colours != Colours::None {
            let first = if effect.colours == Colours::Two {
                "First colour"
            } else {
                "Colour"
            };
            field_label(ui, first, None);
            colour_field(ui, "primary", &mut state.primary, &COLOUR_PRESETS);
            ui.add_space(group);
            if effect.colours == Colours::Two {
                field_label(ui, "Second colour", None);
                colour_field(ui, "secondary", &mut state.secondary, &COLOUR_PRESETS);
                ui.add_space(group);
            }
        }

        field_label(ui, "Brightness", Some(format!("{}%", state.brightness)));
        let mut brightness = f32::from(state.brightness);
        let floor = Some(f32::from(MIN_BRIGHTNESS));
        if slider(
            ui,
            "brightness",
            &mut brightness,
            0.0..=100.0,
            floor,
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

        if effect.speed {
            ui.add_space(group);
            field_label(ui, "Speed", Some(format!("{}%", state.speed)));
            let mut speed = f32::from(state.speed);
            if slider(ui, "speed", &mut speed, 1.0..=100.0, None, "Speed").changed() {
                state.speed = speed.round() as u8;
            }
        }

        if effect.direction {
            ui.add_space(group);
            let p = palette(ui.ctx());
            egui::Sides::new().show(
                ui,
                |ui| {
                    ui.label(
                        RichText::new("Direction")
                            .size(size::BODY)
                            .color(color(p.text)),
                    );
                },
                |ui| {
                    segmented(
                        ui,
                        "direction",
                        &mut state.direction,
                        &[(Direction::Left, "Left"), (Direction::Right, "Right")],
                    );
                },
            );
        }
    });
}
