// SPDX-License-Identifier: GPL-2.0-or-later
//! The Lightbar screen: solid colours for the underglow LEDs.
//!
//! Each side is drawn as a schematic strip of numbered segments, in the
//! vendor's index order; the real position of an LED on the board is not
//! recorded. The selection is interface state and lives in egui memory; the
//! colours live in the shared document.

use std::collections::{BTreeMap, BTreeSet};

use egui::{
    Align, Align2, Button, CornerRadius, EventFilter, FontId, Id, Key, KeyboardShortcut, Layout,
    Modifiers, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2,
    WidgetInfo, WidgetType,
};
use sidewinder_core::{DeviceDef, Rgb, Side};

use super::Outcome;
use crate::model::{COLOUR_PRESETS, Document};
use crate::preview::effect_underglow_colour;
use crate::theme::oklab::{contrast, mix};
use crate::theme::tokens::{radius, size, space};
use crate::theme::{color, palette, semibold};
use crate::widgets::{card, colour_field, paint_focus, section_label, shortcut_hint};

const CONTENT_MAX_WIDTH: f32 = 1240.0;
/// From this content width the colour panel sits beside the strips.
const WIDE_FROM: f32 = 900.0;
const PANEL_WIDTH: f32 = 340.0;
/// From this viewport height (below the bars) the segments grow and the
/// spacing loosens.
const ROOMY_FROM: f32 = 800.0;
const SEGMENT_HEIGHT: f32 = 48.0;
/// From this card width the strips card has room for the range hint.
const RANGE_HINT_FROM: f32 = 560.0;
const SEGMENT_HEIGHT_ROOMY: f32 = 72.0;
/// Segments never get narrower than this, so they stay possible to hit.
const MIN_SEGMENT_WIDTH: f32 = 24.0;
/// Below this width a segment stacks its number and its selection mark.
const COMPACT_SEGMENT_WIDTH: f32 = 52.0;
const BLACK_MESSAGE: &str = "Black would turn those LEDs off. Pick a visible colour.";
const SELECT_ALL: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::A);

/// An underglow LED, keyed like `LightbarState::custom`.
type Led = (Side, u8);

/// One strip as the device lists it.
struct Strip {
    side: Side,
    name: &'static str,
    indices: Vec<u8>,
}

impl Strip {
    fn position(&self, index: u8) -> Option<usize> {
        self.indices.iter().position(|&i| i == index)
    }
}

/// Interface state kept in egui memory between frames.
#[derive(Clone, Default)]
struct View {
    selection: BTreeSet<Led>,
    /// Where a Shift range starts.
    anchor: Option<Led>,
    /// The one segment that takes keyboard focus (roving tab stop).
    cursor: Option<Led>,
    mirror: bool,
    /// The last typed colour was black and was refused.
    black_refused: bool,
}

impl View {
    fn view_id() -> Id {
        Id::new("lightbar_view")
    }

    fn led_id(led: Led) -> Id {
        Id::new(("lightbar_led", led.0, led.1))
    }

    /// Drop anything that is not an LED of this device and make sure the
    /// keyboard cursor sits on a real segment.
    fn fit_to(&mut self, strips: &[Strip]) {
        let exists = |led: &Led| {
            strips
                .iter()
                .any(|s| s.side == led.0 && s.position(led.1).is_some())
        };
        self.selection.retain(exists);
        self.anchor = self.anchor.filter(exists);
        self.cursor = self
            .cursor
            .filter(exists)
            .or_else(|| strips.first().map(|s| (s.side, s.indices[0])));
    }

    /// Select the LEDs between `from` and `to` of one strip, replacing the
    /// selection unless `keep` is set.
    fn select_range(&mut self, strips: &[Strip], from: Led, to: Led, keep: bool) {
        let Some(strip) = strips.iter().find(|s| s.side == from.0 && s.side == to.0) else {
            return;
        };
        let (Some(a), Some(b)) = (strip.position(from.1), strip.position(to.1)) else {
            return;
        };
        if !keep {
            self.selection.clear();
        }
        for &index in &strip.indices[a.min(b)..=a.max(b)] {
            self.selection.insert((strip.side, index));
        }
    }

    fn select_side(&mut self, strips: &[Strip], side: Option<Side>) {
        self.selection = strips
            .iter()
            .filter(|s| side.is_none_or(|side| side == s.side))
            .flat_map(|s| s.indices.iter().map(|&i| (s.side, i)))
            .collect();
        self.anchor = None;
    }

    fn clear(&mut self) {
        self.selection.clear();
        self.anchor = None;
    }
}

/// What the document says about one LED.
/// What each underglow LED would show if it followed the effect, computed once
/// per frame in [`content`] and read by [`displayed`].
type EffectColours = BTreeMap<Led, Rgb>;

fn effect_colours_id() -> egui::Id {
    egui::Id::new("lightbar-effect-colours")
}

/// The colour of an LED as shown, and whether it is a custom colour (not the
/// effect's own).
fn displayed(ui: &Ui, doc: &Document, led: Led) -> (Rgb, bool) {
    match doc.lightbar.custom.get(&led) {
        Some(&colour) => (colour, true),
        None => {
            let colours = ui.data(|data| data.get_temp::<EffectColours>(effect_colours_id()));
            (
                colours
                    .and_then(|c| c.get(&led).copied())
                    .unwrap_or(Rgb::BLACK),
                false,
            )
        }
    }
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Left => "Left",
        Side::Right => "Right",
    }
}

fn leds(count: usize) -> String {
    if count == 1 {
        "1 LED".to_owned()
    } else {
        format!("{count} LEDs")
    }
}

fn strips_of(device: &DeviceDef) -> Vec<Strip> {
    [Side::Left, Side::Right]
        .into_iter()
        .filter_map(|side| {
            let mut indices: Vec<u8> = device
                .underglow
                .iter()
                .filter(|led| led.side == side)
                .map(|led| led.index)
                .collect();
            indices.sort_unstable();
            (!indices.is_empty()).then_some(Strip {
                side,
                name: match side {
                    Side::Left => "Left strip",
                    Side::Right => "Right strip",
                },
                indices,
            })
        })
        .collect()
}

/// Draw the screen, editing `doc.lightbar`. Returns true when the content is
/// taller than the window, so the page scrolls. The layout is meant to fit
/// without scrolling at common desktop sizes (1280x720 and up).
pub fn show(ui: &mut Ui, device: &DeviceDef, doc: &mut Document) -> Outcome {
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
                        content(ui, device, doc, viewport_height);
                    },
                );
            });
        });
    Outcome {
        overflows: output.content_size.y > output.inner_rect.height() + 0.5,
        apply: false,
    }
}

/// Lay out `add` in a column of exactly `width`.
fn column(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        add(ui);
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

fn content(ui: &mut Ui, device: &DeviceDef, doc: &mut Document, viewport_height: f32) {
    let p = palette(ui.ctx());
    ui.add_space(super::TITLE_TOP);
    ui.label(
        RichText::new("Lightbar")
            .text_style(TextStyle::Heading)
            .color(color(p.text)),
    );
    ui.add_space(super::TITLE_GAP);

    let effect_colours: EffectColours = device
        .underglow
        .iter()
        .map(|led| {
            let key = (led.side, led.index);
            (
                key,
                effect_underglow_colour(ui.ctx(), device, doc, led.side, led.index),
            )
        })
        .collect();
    ui.data_mut(|data| data.insert_temp(effect_colours_id(), effect_colours));

    let strips = strips_of(device);
    if strips.is_empty() {
        card(ui, |ui| {
            section_label(ui, "No underglow LEDs");
            caption(
                ui,
                "Sidewinder cannot set the color of this keyboard's edge LEDs.",
            );
        });
        return;
    }

    let mut view: View = ui
        .data(|data| data.get_temp(View::view_id()))
        .unwrap_or_default();
    view.fit_to(&strips);
    handle_keys(ui, &strips, &mut view);

    let roomy = viewport_height >= ROOMY_FROM;
    let gap = if roomy { space::XL } else { space::LG };
    if !doc.lighting.effect.effect().accepts_underglow_overrides() {
        notice(ui, doc);
        ui.add_space(gap);
    }

    let available = ui.available_width();
    if available >= WIDE_FROM {
        let left = available - PANEL_WIDTH - gap;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            column(ui, left, |ui| {
                strips_card(ui, doc, &strips, &mut view, roomy)
            });
            column(ui, PANEL_WIDTH, |ui| {
                colour_panel(ui, doc, &strips, &mut view, roomy);
            });
        });
    } else {
        strips_card(ui, doc, &strips, &mut view, roomy);
        ui.add_space(gap);
        colour_panel(ui, doc, &strips, &mut view, roomy);
    }
    if roomy {
        ui.add_space(super::PAGE_BOTTOM);
    }
    ui.data_mut(|data| data.insert_temp(View::view_id(), view));
}

/// Say, without alarm, that the current effect hides these colours.
fn notice(ui: &mut Ui, doc: &Document) {
    let p = palette(ui.ctx());
    let effect = doc.lighting.effect.effect().name();
    egui::Frame::new()
        .fill(color(p.accent_subtle))
        .stroke(Stroke::new(1.0, color(p.border)))
        .corner_radius(CornerRadius::same(radius::CARD))
        .inner_margin(egui::Margin::same(space::MD as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = space::MD;
                let (mark, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                ui.painter().circle_stroke(
                    mark.center(),
                    9.0,
                    Stroke::new(1.5, color(p.accent_fg)),
                );
                ui.painter().text(
                    mark.center(),
                    Align2::CENTER_CENTER,
                    "i",
                    semibold(size::CAPTION),
                    color(p.accent_fg),
                );
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(format!("{effect} runs the whole board"))
                            .font(semibold(size::BODY))
                            .color(color(p.text)),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Custom underglow is only sent with Static and Custom keys. \
                             With {effect}, every LED follows the effect. You can still \
                             edit colours here; they show again when you switch back."
                        ))
                        .size(size::CAPTION)
                        .color(color(p.text_muted)),
                    );
                });
            });
        });
}

/// Keyboard handling that needs the whole picture: arrows between segments,
/// Ctrl+A and Escape. Runs before drawing so the new focus is in place.
fn handle_keys(ui: &mut Ui, strips: &[Strip], view: &mut View) {
    let typing = ui.ctx().egui_wants_keyboard_input();
    if !typing {
        if ui.input_mut(|input| input.consume_shortcut(&SELECT_ALL)) {
            view.select_side(strips, None);
        } else if !view.selection.is_empty()
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            view.clear();
        }
    }

    let focused = strips.iter().enumerate().find_map(|(si, strip)| {
        strip.indices.iter().enumerate().find_map(|(n, &index)| {
            ui.memory(|m| m.has_focus(View::led_id((strip.side, index))))
                .then_some((si, n))
        })
    });
    let Some((si, n)) = focused else { return };
    let strip = &strips[si];
    let led = (strip.side, strip.indices[n]);
    let id = View::led_id(led);
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            id,
            EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
                ..EventFilter::default()
            },
        );
    });
    let (dx, dy, shift) = ui.input(|input| {
        let step = |plus: Key, minus: Key| {
            i32::from(input.key_pressed(plus)) - i32::from(input.key_pressed(minus))
        };
        let home = i32::from(input.key_pressed(Key::Home));
        let end = i32::from(input.key_pressed(Key::End));
        let dx = if home + end > 0 {
            // A jump to either end of the strip.
            if home > 0 { i32::MIN / 2 } else { i32::MAX / 2 }
        } else {
            step(Key::ArrowRight, Key::ArrowLeft)
        };
        (
            dx,
            step(Key::ArrowDown, Key::ArrowUp),
            input.modifiers.shift,
        )
    });
    let target = if dx != 0 {
        let next = (n as i64 + i64::from(dx)).clamp(0, strip.indices.len() as i64 - 1) as usize;
        Some((si, next))
    } else if dy != 0 {
        let other = (si as i32 + dy).clamp(0, strips.len() as i32 - 1) as usize;
        let next = n.min(strips[other].indices.len() - 1);
        Some((other, next))
    } else {
        None
    };
    let Some((target_strip, target_n)) = target else {
        return;
    };
    let to = (
        strips[target_strip].side,
        strips[target_strip].indices[target_n],
    );
    if to == led {
        return;
    }
    view.cursor = Some(to);
    ui.memory_mut(|memory| memory.request_focus(View::led_id(to)));
    if shift && dx != 0 {
        let anchor = view.anchor.filter(|a| a.0 == led.0).unwrap_or(led);
        view.anchor = Some(anchor);
        view.select_range(strips, anchor, to, false);
    }
}

fn strips_card(ui: &mut Ui, doc: &mut Document, strips: &[Strip], view: &mut View, roomy: bool) {
    let segment_height = if roomy {
        SEGMENT_HEIGHT_ROOMY
    } else {
        SEGMENT_HEIGHT
    };
    let group = if roomy { space::LG } else { space::MD };
    card(ui, |ui| {
        section_label(ui, "Underglow LEDs");
        caption(
            ui,
            "A schematic: LEDs are numbered along each strip, not placed as on the board.",
        );
        ui.add_space(group);
        quick_selectors(ui, strips, view);
        ui.add_space(group);
        for (si, strip) in strips.iter().enumerate() {
            if si > 0 {
                ui.add_space(group);
            }
            strip_header(ui, strip, view);
            ui.add_space(space::SM);
            segments(ui, doc, strips, si, view, segment_height);
        }
        ui.add_space(group);
        if legend(ui, doc) {
            doc.lightbar.custom.clear();
        }
    });
}

fn quick_selectors(ui: &mut Ui, strips: &[Strip], view: &mut View) {
    let p = palette(ui.ctx());
    let wide = ui.available_width() >= RANGE_HINT_FROM;
    egui::Sides::new().shrink_left().show(
        ui,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(space::SM);
                ui.label(
                    RichText::new("Select")
                        .size(size::BODY)
                        .color(color(p.text_muted)),
                );
                let all = ui.button("All");
                if all
                    .on_hover_text(format!(
                        "Select every LED ({})",
                        shortcut_hint(ui.ctx(), &SELECT_ALL)
                    ))
                    .clicked()
                {
                    view.select_side(strips, None);
                }
                if strips.len() > 1 {
                    for strip in strips {
                        let label = format!("{} side", side_name(strip.side));
                        if ui.button(label).clicked() {
                            view.select_side(strips, Some(strip.side));
                        }
                    }
                }
                let none = ui.add_enabled(!view.selection.is_empty(), Button::new("None"));
                if none
                    .on_hover_text("Clear the selection (Esc)")
                    .on_disabled_hover_text("Nothing is selected")
                    .clicked()
                {
                    view.clear();
                }
            });
        },
        |ui| {
            if wide {
                caption(ui, "Shift+click or drag selects a range");
            }
        },
    );
}

fn strip_header(ui: &mut Ui, strip: &Strip, view: &View) {
    let p = palette(ui.ctx());
    let chosen = view
        .selection
        .iter()
        .filter(|led| led.0 == strip.side)
        .count();
    egui::Sides::new().shrink_left().truncate().show(
        ui,
        |ui| {
            ui.label(
                RichText::new(strip.name)
                    .font(semibold(size::BODY))
                    .color(color(p.text)),
            );
        },
        |ui| {
            if chosen > 0 {
                ui.label(
                    RichText::new(format!("{chosen} of {} selected", strip.indices.len()))
                        .size(size::CAPTION)
                        .color(color(p.text_muted)),
                );
            }
        },
    );
}

/// One strip of interactive segments.
fn segments(
    ui: &mut Ui,
    doc: &Document,
    strips: &[Strip],
    si: usize,
    view: &mut View,
    height: f32,
) {
    let strip = &strips[si];
    let count = strip.indices.len();
    let gap = space::SM;
    let width = ui.available_width();
    let segment = ((width - gap * (count as f32 - 1.0)) / count as f32).max(MIN_SEGMENT_WIDTH);
    let (area, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());

    for (n, &index) in strip.indices.iter().enumerate() {
        let led = (strip.side, index);
        let left = area.left() + n as f32 * (segment + gap);
        let rect = Rect::from_min_max(
            Pos2::new(left.round(), area.top()),
            Pos2::new((left + segment).round(), area.bottom()),
        );
        let id = View::led_id(led);
        // Only the cursor segment is a tab stop; the arrows move between them.
        let sense = if view.cursor == Some(led) {
            Sense::click_and_drag()
        } else {
            Sense::CLICK | Sense::DRAG
        };
        let response = ui.interact(rect, id, sense);

        if response.drag_started() {
            view.anchor = Some(led);
            view.cursor = Some(led);
            view.selection = BTreeSet::from([led]);
            ui.memory_mut(|memory| memory.request_focus(id));
        } else if response.dragged()
            && let Some(pointer) = ui.input(|input| input.pointer.interact_pos())
            && let Some(anchor) = view.anchor.filter(|a| a.0 == strip.side)
        {
            let along = ((pointer.x - area.left()) / (segment + gap)).floor();
            let hovered = (along.max(0.0) as usize).min(count - 1);
            let end = (strip.side, strip.indices[hovered]);
            view.cursor = Some(end);
            view.select_range(strips, anchor, end, false);
        }
        if response.clicked() {
            view.cursor = Some(led);
            ui.memory_mut(|memory| memory.request_focus(id));
            let extend = ui.input(|input| input.modifiers.shift);
            match view.anchor.filter(|a| extend && a.0 == strip.side) {
                Some(anchor) => view.select_range(strips, anchor, led, true),
                None => {
                    if !view.selection.remove(&led) {
                        view.selection.insert(led);
                    }
                    view.anchor = Some(led);
                }
            }
        }

        let selected = view.selection.contains(&led);
        let (colour, custom) = displayed(ui, doc, led);
        let name = format!("{} LED {}", side_name(strip.side), index + 1);
        let state = if custom {
            colour.to_string()
        } else {
            "Follows the effect".to_owned()
        };
        response.widget_info(|| {
            let mut widget = WidgetInfo::selected(WidgetType::Checkbox, true, selected, &name);
            widget.current_text_value = Some(state.clone());
            widget
        });
        paint_segment(ui, &response, rect, index + 1, colour, custom, selected);
        let tip = if custom {
            format!("{name}: custom colour {colour}")
        } else {
            format!("{name} follows the effect ({colour})")
        };
        response.on_hover_text(tip);
    }
}

/// The ink that reads best on `fill`.
fn ink_on(fill: Rgb) -> Rgb {
    if contrast(fill, Rgb::BLACK) >= contrast(fill, Rgb::WHITE) {
        Rgb::BLACK
    } else {
        Rgb::WHITE
    }
}

fn paint_segment(
    ui: &Ui,
    response: &egui::Response,
    rect: Rect,
    number: u8,
    colour: Rgb,
    custom: bool,
    selected: bool,
) {
    let p = palette(ui.ctx());
    let corner = CornerRadius::same(radius::CONTROL);
    let painter = ui.painter();
    // A custom colour is shown as it is; an LED that follows the effect shows
    // the effect's colour dimmed and hatched.
    let base = if custom {
        colour
    } else {
        mix(colour, p.raised, 0.6)
    };
    let ink = ink_on(base);
    let fill = if response.is_pointer_button_down_on() {
        mix(base, ink, 0.18)
    } else if response.hovered() {
        mix(base, ink, 0.08)
    } else {
        base
    };
    painter.rect_filled(rect, corner, color(fill));
    if !custom {
        hatch(
            painter,
            rect.shrink(1.0),
            Stroke::new(1.0, color(mix(fill, ink, 0.22))),
        );
    }
    let edge = if response.hovered() {
        Stroke::new(1.5, color(p.text))
    } else {
        Stroke::new(1.0, color(p.border_strong))
    };
    painter.rect_stroke(rect, corner, edge, StrokeKind::Inside);

    let compact = rect.width() < COMPACT_SEGMENT_WIDTH;
    let number_at = if compact {
        Align2::CENTER_TOP
    } else {
        Align2::LEFT_TOP
    };
    let number_pos = if compact {
        Pos2::new(rect.center().x, rect.top() + space::SM)
    } else {
        rect.left_top() + Vec2::splat(space::SM)
    };
    painter.text(
        number_pos,
        number_at,
        number.to_string(),
        semibold(size::BODY),
        color(ink),
    );
    let note = if custom {
        colour.to_string()
    } else {
        "Effect".to_owned()
    };
    let font = FontId::proportional(size::CAPTION);
    let galley = painter.layout_no_wrap(note, font, color(ink));
    if galley.size().x + space::LG <= rect.width() {
        painter.galley(
            Pos2::new(
                rect.left() + space::SM,
                rect.bottom() - space::SM - galley.size().y,
            ),
            galley,
            color(ink),
        );
    }
    if selected {
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(3.0, color(p.accent_fg)),
            StrokeKind::Inside,
        );
        painter.rect_stroke(
            rect.shrink(3.0),
            CornerRadius::same(radius::CONTROL - 3),
            Stroke::new(1.5, color(p.raised)),
            StrokeKind::Inside,
        );
        let centre = if compact {
            Pos2::new(rect.center().x, rect.bottom() - space::LG)
        } else {
            Pos2::new(rect.right() - space::LG, rect.top() + space::LG)
        };
        check_badge(painter, centre, 9.0, color(p.accent), color(p.on_accent));
    }
    if response.has_focus() {
        paint_focus(ui, rect, f32::from(radius::CONTROL));
    }
}

/// A filled disc with a tick: the selection mark that does not rely on colour.
fn check_badge(
    painter: &Painter,
    centre: Pos2,
    radius: f32,
    fill: egui::Color32,
    ink: egui::Color32,
) {
    painter.circle_filled(centre, radius, fill);
    let tick = Stroke::new(2.0, ink);
    let k = radius / 9.0;
    painter.line_segment(
        [
            centre + Vec2::new(-4.0, 0.5) * k,
            centre + Vec2::new(-1.0, 3.5) * k,
        ],
        tick,
    );
    painter.line_segment(
        [
            centre + Vec2::new(-1.0, 3.5) * k,
            centre + Vec2::new(4.5, -3.5) * k,
        ],
        tick,
    );
}

/// Diagonal lines clipped to `rect`.
fn hatch(painter: &Painter, rect: Rect, stroke: Stroke) {
    let clipped = painter.with_clip_rect(rect);
    let mut x = rect.left() - rect.height();
    while x < rect.right() {
        clipped.line_segment(
            [
                Pos2::new(x, rect.bottom()),
                Pos2::new(x + rect.height(), rect.top()),
            ],
            stroke,
        );
        x += space::SM;
    }
}

/// What the two marks on a segment mean, and the way back to the effect.
/// Returns true when the user asked to clear every custom colour.
fn legend(ui: &mut Ui, doc: &Document) -> bool {
    let mut clear_all = false;
    let p = palette(ui.ctx());
    let item = |ui: &mut Ui, selected: bool, text: &str| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(28.0, 20.0), Sense::hover());
        let corner = CornerRadius::same(radius::CONTROL - 2);
        let ink = p.text_muted;
        ui.painter().rect_stroke(
            rect,
            corner,
            Stroke::new(1.0, color(p.border_strong)),
            StrokeKind::Inside,
        );
        if selected {
            check_badge(
                ui.painter(),
                rect.center(),
                7.0,
                color(p.accent),
                color(p.on_accent),
            );
        } else {
            hatch(
                ui.painter(),
                rect.shrink(1.0),
                Stroke::new(1.0, color(mix(p.raised, ink, 0.5))),
            );
        }
        ui.label(
            RichText::new(text)
                .size(size::CAPTION)
                .color(color(p.text_muted)),
        );
    };
    let custom = doc.lightbar.custom.len();
    egui::Sides::new().shrink_left().show(
        ui,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = space::SM;
                item(ui, false, "Follows the effect");
                ui.add_space(space::SM);
                item(ui, true, "Selected");
            });
        },
        |ui| {
            let sync = ui.add_enabled(custom > 0, Button::new("Sync all with keyboard"));
            let sync = if custom == 0 {
                sync.on_disabled_hover_text("Every LED already follows the effect")
            } else {
                sync.on_hover_text(
                    "Clear every custom colour so all LEDs follow the keyboard effect",
                )
            };
            clear_all = sync.clicked();
        },
    );
    clear_all
}

fn colour_panel(ui: &mut Ui, doc: &mut Document, strips: &[Strip], view: &mut View, roomy: bool) {
    let p = palette(ui.ctx());
    let group = if roomy { space::LG } else { space::MD };
    if !ui.ctx().egui_wants_keyboard_input() {
        view.black_refused = false;
    }
    card(ui, |ui| {
        section_label(ui, "Colour");
        let chosen: Vec<Led> = view.selection.iter().copied().collect();
        let empty = chosen.is_empty();
        if empty {
            caption(ui, "Select one or more LEDs to colour them.");
        } else {
            let custom: Vec<Rgb> = chosen
                .iter()
                .filter_map(|led| doc.lightbar.custom.get(led).copied())
                .collect();
            let summary = match custom.first() {
                None => "Following the effect".to_owned(),
                Some(&first)
                    if custom.len() == chosen.len() && custom.iter().all(|&c| c == first) =>
                {
                    format!("All {first}")
                }
                Some(_) if custom.len() == chosen.len() => "Different custom colours".to_owned(),
                Some(_) => format!(
                    "{} custom, {} following the effect",
                    custom.len(),
                    chosen.len() - custom.len()
                ),
            };
            ui.label(
                RichText::new(format!("{} selected", leds(chosen.len())))
                    .font(semibold(size::BODY))
                    .color(color(p.text)),
            );
            caption(ui, &summary);
        }
        ui.add_space(group);

        // Show the first selected LED's colour in the field; the summary above
        // says when the selection is not uniform.
        let shown = chosen
            .first()
            .map_or(doc.base_colour(), |&led| displayed(ui, doc, led).0);
        let mut value = shown;
        let changed = ui
            .add_enabled_ui(!empty, |ui| {
                colour_field(ui, "lightbar_colour", &mut value, &COLOUR_PRESETS)
            })
            .inner;
        if changed {
            if value == Rgb::BLACK {
                view.black_refused = true;
            } else {
                view.black_refused = false;
                paint_selection(doc, strips, view, Some(value));
            }
        }
        if view.black_refused {
            ui.add_space(space::XS);
            ui.label(
                RichText::new(BLACK_MESSAGE)
                    .size(size::CAPTION)
                    .color(color(p.error)),
            );
        }
        ui.add_space(group);

        if strips.len() > 1 {
            ui.checkbox(&mut view.mirror, "Mirror to the other side")
                .on_hover_text(
                    "A colour on one LED also goes to the same number on the other strip",
                );
            caption(
                ui,
                "Painting a left LED also paints the same number on the right, and the other way round.",
            );
            ui.add_space(group);
        }

        let any_custom = chosen
            .iter()
            .any(|led| doc.lightbar.custom.contains_key(led));
        let reset = ui.add_enabled(!empty && any_custom, Button::new("Use effect colour"));
        let reset = if empty {
            reset.on_disabled_hover_text("Select one or more LEDs first")
        } else if !any_custom {
            reset.on_disabled_hover_text("The selected LEDs already follow the effect")
        } else {
            reset.on_hover_text(
                "Clear the custom colour so the selected LEDs follow the keyboard effect",
            )
        };
        if reset.clicked() {
            paint_selection(doc, strips, view, None);
        }
    });
}

/// Write `colour` (or, for `None`, the effect) to the selection, and to the
/// matching LEDs of the other strip when mirroring.
fn paint_selection(doc: &mut Document, strips: &[Strip], view: &View, colour: Option<Rgb>) {
    for &(side, index) in &view.selection {
        let other = match side {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        };
        let mirrored = (view.mirror
            && strips
                .iter()
                .any(|s| s.side == other && s.position(index).is_some()))
        .then_some((other, index));
        for led in std::iter::once((side, index)).chain(mirrored) {
            match colour {
                Some(colour) => {
                    doc.lightbar.custom.insert(led, colour);
                }
                None => {
                    doc.lightbar.custom.remove(&led);
                }
            }
        }
    }
}
