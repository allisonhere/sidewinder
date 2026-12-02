// SPDX-License-Identifier: GPL-2.0-or-later
//! The Lighting screen: a live preview of the keyboard, the effect list and
//! the controls for the chosen effect.

use egui::{Align, Layout, RichText, TextStyle, Ui, Vec2};
use sidewinder_core::{DeviceDef, Rgb};
use sidewinder_engine::{Effect, EffectId, Kind, ParamKind, ParamSpec, Params, Value, all};

use super::{Outcome, page};
use crate::model::{COLOUR_PRESETS, Document, MIN_BRIGHTNESS};
use crate::preview::{card_stops, layout};
use crate::theme::tokens::{size, space};
use crate::theme::{color, palette};
use crate::widgets::{
    ChipTone, card, chip, colour_field_named, document_preview, effect_card, section_label,
    segmented, slider,
};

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
pub fn show(ui: &mut Ui, device: &DeviceDef, doc: &mut Document) -> Outcome {
    page(ui, |ui, viewport_height| {
        content(ui, device, doc, viewport_height)
    })
}

/// Lay out `add` in a column of exactly `width`.
fn column(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        add(ui);
    });
}

fn content(ui: &mut Ui, device: &DeviceDef, doc: &mut Document, viewport_height: f32) {
    let p = palette(ui.ctx());
    ui.add_space(super::TITLE_TOP);
    ui.label(
        RichText::new("Lighting")
            .text_style(TextStyle::Heading)
            .color(color(p.text)),
    );
    ui.add_space(super::TITLE_GAP);

    let roomy = viewport_height >= ROOMY_FROM;
    let gap = if roomy { space::XL } else { space::LG };
    let unit = if roomy { KEY_UNIT_ROOMY } else { KEY_UNIT };
    let available = ui.available_width();
    if available >= WIDE_FROM {
        let left = available - INSPECTOR_WIDTH - gap;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            column(ui, left, |ui| {
                preview(ui, device, doc, unit);
                ui.add_space(gap);
                effects(ui, device, doc, roomy);
            });
            column(ui, INSPECTOR_WIDTH, |ui| inspector(ui, doc, roomy));
        });
    } else {
        preview(ui, device, doc, unit);
        ui.add_space(gap);
        if available >= TWO_COLUMN_FROM {
            let left = available - NARROW_INSPECTOR_WIDTH - gap;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                column(ui, left, |ui| effects(ui, device, doc, roomy));
                column(ui, NARROW_INSPECTOR_WIDTH, |ui| inspector(ui, doc, roomy));
            });
        } else {
            effects(ui, device, doc, roomy);
            ui.add_space(gap);
            inspector(ui, doc, roomy);
        }
    }
    ui.add_space(super::PAGE_BOTTOM);
}

fn preview(ui: &mut Ui, device: &DeviceDef, doc: &Document, max_unit: f32) {
    card(ui, |ui| {
        document_preview(ui, device, doc, max_unit);
    });
}

fn effects(ui: &mut Ui, device: &DeviceDef, doc: &mut Document, roomy: bool) {
    section_label(ui, "Effect");
    ui.add_space(space::XS);
    let gap = space::SM;
    let available = ui.available_width();
    let columns = (((available + gap) / (CARD_MIN_WIDTH + gap)).floor() as usize).max(1);
    let width = (available - gap * (columns as f32 - 1.0)) / columns as f32;
    let layout = layout(ui.ctx(), device);
    let offered: Vec<&dyn Effect> = all()
        .iter()
        .copied()
        .filter(|effect| offers(device, *effect))
        .collect();
    for row in offered.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &effect in row {
                let selected = doc.lighting.effect == effect.id();
                let stops = card_stops(&layout, effect, &doc.lighting.params);
                if effect_card(ui, width, effect, selected, &stops, roomy).clicked() {
                    doc.lighting.effect = effect.id();
                }
            }
        });
    }
}

/// Whether the keyboard can run `effect`: the ones sent as a firmware command
/// must be in its definition; streamed effects and per-key colours work on any.
fn offers(device: &DeviceDef, effect: &dyn Effect) -> bool {
    let firmware_command = effect.kind() == Kind::Firmware
        && !effect.accepts_key_overrides()
        && effect.id() != EffectId::DIRECT;
    !firmware_command
        || device
            .hw_effects
            .iter()
            .any(|id| id == effect.id().as_str())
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

/// The control for one parameter, built from its spec.
fn param_control(ui: &mut Ui, params: &mut Params, spec: &ParamSpec) {
    let p = palette(ui.ctx());
    match (spec.kind, params.value(spec)) {
        (ParamKind::Colour { .. }, Value::Colour(mut colour)) => {
            field_label(ui, spec.label, None);
            let warning_id = ui.id().with(("black-refused", spec.id));
            let before = colour;
            if colour_field_named(ui, spec.id, spec.label, &mut colour, &COLOUR_PRESETS) {
                let refused = colour == Rgb::BLACK;
                ui.data_mut(|data| data.insert_temp(warning_id, refused));
                if !refused {
                    params.set(spec.id, Value::Colour(colour));
                } else {
                    colour = before;
                }
            }
            let _ = colour;
            if ui
                .data(|data| data.get_temp::<bool>(warning_id))
                .unwrap_or(false)
            {
                ui.label(
                    RichText::new("Black would turn the keys off. Pick a visible colour.")
                        .size(size::CAPTION)
                        .color(color(p.error)),
                );
            }
        }
        (ParamKind::Slider { min, max, unit, .. }, Value::Int(value)) => {
            field_label(ui, spec.label, Some(format!("{value}{unit}")));
            let mut number = value as f32;
            if slider(
                ui,
                spec.id,
                &mut number,
                min as f32..=max as f32,
                None,
                spec.label,
            )
            .changed()
            {
                params.set(spec.id, Value::Int(number.round() as i32));
            }
        }
        (ParamKind::Choice { options, .. }, Value::Choice(current)) => {
            let mut chosen = current;
            egui::Sides::new().show(
                ui,
                |ui| {
                    ui.label(
                        RichText::new(spec.label)
                            .size(size::BODY)
                            .color(color(p.text)),
                    );
                },
                |ui| {
                    let choices: Vec<(&'static str, &str)> =
                        options.iter().map(|o| (o.id, o.label)).collect();
                    segmented(ui, spec.id, &mut chosen, &choices);
                },
            );
            if chosen != current {
                params.set(spec.id, Value::Choice(chosen));
            }
        }
        (ParamKind::Toggle { .. }, Value::Toggle(mut on)) => {
            if ui.checkbox(&mut on, spec.label).changed() {
                params.set(spec.id, Value::Toggle(on));
            }
        }
        _ => {}
    }
}

fn inspector(ui: &mut Ui, doc: &mut Document, roomy: bool) {
    let effect = doc.lighting.effect.effect();
    let group = if roomy { space::LG } else { space::MD };
    card(ui, |ui| {
        egui::Sides::new().shrink_left().truncate().show(
            ui,
            |ui| section_label(ui, effect.name()),
            |ui| {
                let (text, tip) = match effect.kind() {
                    Kind::Firmware => ("Firmware", "Runs on the keyboard itself."),
                    Kind::Software => (
                        "Software",
                        "Sidewinder computes each frame and streams it to the keyboard.",
                    ),
                };
                chip(ui, text, ChipTone::Neutral).on_hover_text(tip);
            },
        );
        caption(ui, effect.blurb());
        ui.add_space(group);

        if effect.accepts_key_overrides() {
            caption(ui, "Paint individual keys in the Matrix tab.");
            ui.add_space(group);
        }

        let specs = effect.params();
        let is_colour = |spec: &&ParamSpec| matches!(spec.kind, ParamKind::Colour { .. });
        for spec in specs.iter().filter(is_colour) {
            param_control(ui, &mut doc.lighting.params, spec);
            ui.add_space(group);
        }

        field_label(
            ui,
            "Brightness",
            Some(format!("{}%", doc.lighting.brightness)),
        );
        let mut brightness = f32::from(doc.lighting.brightness);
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
            doc.lighting.brightness = brightness.round() as u8;
        }
        caption(
            ui,
            &format!("The lowest setting is {MIN_BRIGHTNESS}% so the keys stay visible."),
        );

        for spec in specs.iter().filter(|spec| !is_colour(spec)) {
            ui.add_space(group);
            param_control(ui, &mut doc.lighting.params, spec);
        }
    });
}
