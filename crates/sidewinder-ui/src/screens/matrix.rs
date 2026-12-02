// SPDX-License-Identifier: GPL-2.0-or-later
//! The Matrix screen: paint individual keys.
//!
//! The keyboard itself is the editing surface. Keys that are not painted take
//! the base colour, so the board can never end up dark by leaving keys alone,
//! and black is refused everywhere.

use egui::{Button, CursorIcon, EventFilter, Id, Key, Modifiers, RichText, Sense, Ui};
use sidewinder_core::{DeviceDef, Rgb, Side};

use super::{Outcome, page};
use crate::model::{COLOUR_PRESETS, Document};
use crate::theme::tokens::{size, space};
use crate::theme::{color, palette};
use crate::widgets::{
    CanvasOptions, KeyboardPreview, card, colour_field_named, keyboard_canvas, section_label,
    segmented,
};
use egui::TextStyle;
use sidewinder_engine::EffectId;

const WIDE_FROM: f32 = 900.0;
const INSPECTOR_WIDTH: f32 = 340.0;
const KEY_UNIT: f32 = 44.0;
const KEY_UNIT_ROOMY: f32 = 48.0;
const ROOMY_FROM: f32 = 800.0;
const HISTORY_LIMIT: usize = 100;
const BLACK_REFUSED: &str = "Black would turn keys off. Pick a visible colour.";

const UNDO: egui::KeyboardShortcut = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);

/// What a click or drag on a key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Paint,
    Erase,
    Pick,
}

/// Editing state that lives only while the screen is in use.
#[derive(Debug, Clone)]
struct Editor {
    tool: Tool,
    paint: Rgb,
    /// The key the keyboard cursor is on.
    cursor: Option<(u8, u8)>,
    /// The last cell changed in the current stroke, so a drag does not repeat.
    last_cell: Option<(u8, u8)>,
    stroking: bool,
    /// Pointer position at the previous frame of the stroke.
    last_pos: Option<egui::Pos2>,
    warning: Option<&'static str>,
    /// The effect that was replaced by Custom keys when the first key was
    /// painted, so the screen can say so.
    switched_from: Option<&'static str>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            tool: Tool::Paint,
            paint: COLOUR_PRESETS[0],
            cursor: None,
            last_cell: None,
            stroking: false,
            last_pos: None,
            warning: None,
            switched_from: None,
        }
    }
}

/// What undo restores: the painted keys and the base colour.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Snapshot {
    painted: std::collections::BTreeMap<(u8, u8), Rgb>,
    base: Rgb,
}

impl Snapshot {
    fn of(doc: &Document) -> Self {
        Self {
            painted: doc.matrix.painted.clone(),
            base: doc.base_colour(),
        }
    }

    fn restore(self, doc: &mut Document) {
        doc.matrix.painted = self.painted;
        doc.set_base_colour(self.base);
    }
}

/// Undo and redo snapshots.
#[derive(Debug, Clone, Default)]
struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

impl History {
    /// Remember `before` as an undo step and drop the redo branch.
    fn record(&mut self, before: &Snapshot) {
        if self.undo.last() != Some(before) {
            self.undo.push(before.clone());
            if self.undo.len() > HISTORY_LIMIT {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
    }

    fn undo(&mut self, doc: &mut Document) -> bool {
        match self.undo.pop() {
            Some(previous) => {
                self.redo.push(Snapshot::of(doc));
                previous.restore(doc);
                true
            }
            None => false,
        }
    }

    fn redo(&mut self, doc: &mut Document) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(Snapshot::of(doc));
                next.restore(doc);
                true
            }
            None => false,
        }
    }
}

/// Direction for moving the keyboard cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Left,
    Right,
    Up,
    Down,
}

/// The key next to `from` in a direction, or `from` itself at an edge. Up and
/// down pick the key in the neighbouring row whose centre is nearest.
fn neighbour(device: &DeviceDef, from: (u8, u8), step: Step) -> (u8, u8) {
    let rects: Vec<_> = device.key_rects().collect();
    let Some(here) = rects.iter().find(|r| (r.row, r.key.col) == from) else {
        return from;
    };
    let centre = here.x + here.w / 2.0;
    let target = match step {
        Step::Left => rects
            .iter()
            .filter(|r| r.row == here.row && r.x < here.x)
            .max_by(|a, b| a.x.total_cmp(&b.x)),
        Step::Right => rects
            .iter()
            .filter(|r| r.row == here.row && r.x > here.x)
            .min_by(|a, b| a.x.total_cmp(&b.x)),
        Step::Up | Step::Down => {
            let row = match step {
                Step::Up => here.row.checked_sub(1),
                _ => here.row.checked_add(1),
            };
            row.and_then(|row| {
                rects.iter().filter(|r| r.row == row).min_by(|a, b| {
                    let da = (a.x + a.w / 2.0 - centre).abs();
                    let db = (b.x + b.w / 2.0 - centre).abs();
                    da.total_cmp(&db)
                })
            })
        }
    };
    target.map_or(from, |r| (r.row, r.key.col))
}

fn total_keys(device: &DeviceDef) -> usize {
    device.rows.iter().map(|row| row.keys.len()).sum()
}

/// Draw the screen, editing `doc.matrix`.
pub fn show(ui: &mut Ui, device: &DeviceDef, doc: &mut Document) -> Outcome {
    page(ui, |ui, viewport_height| {
        content(ui, device, doc, viewport_height)
    })
}

fn content(ui: &mut Ui, device: &DeviceDef, doc: &mut Document, viewport_height: f32) {
    let p = palette(ui.ctx());
    let editor_id = Id::new("matrix-editor");
    let history_id = Id::new("matrix-history");
    let mut editor: Editor = ui.data(|data| data.get_temp(editor_id)).unwrap_or_default();
    let mut history: History = ui
        .data(|data| data.get_temp(history_id))
        .unwrap_or_default();

    // Undo and redo work wherever the focus is, as long as the screen is open.
    if ui.input_mut(|input| input.consume_shortcut(&REDO)) {
        history.redo(doc);
    } else if ui.input_mut(|input| input.consume_shortcut(&UNDO)) {
        history.undo(doc);
    }

    ui.add_space(super::TITLE_TOP);
    ui.label(
        RichText::new("Keyboard matrix")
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
                canvas(ui, device, doc, &mut editor, &mut history, unit, roomy);
            });
            column(ui, INSPECTOR_WIDTH, |ui| {
                inspector(ui, device, doc, &mut editor, &mut history, roomy);
            });
        });
    } else {
        canvas(ui, device, doc, &mut editor, &mut history, unit, roomy);
        ui.add_space(gap);
        inspector(ui, device, doc, &mut editor, &mut history, roomy);
    }
    ui.add_space(super::PAGE_BOTTOM);

    ui.data_mut(|data| {
        data.insert_temp(editor_id, editor);
        data.insert_temp(history_id, history);
    });
}

fn column(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        egui::Vec2::new(width, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            add(ui);
        },
    );
}

/// Apply the tool to one key.
fn apply_tool(doc: &mut Document, editor: &mut Editor, tool: Tool, cell: (u8, u8)) {
    match tool {
        Tool::Paint => {
            if editor.paint == doc.base_colour() {
                doc.matrix.painted.remove(&cell);
            } else {
                doc.matrix.painted.insert(cell, editor.paint);
                // Painting a key means the user wants it shown. Only Custom keys
                // sends painted keys, so switch to it and say so.
                if doc.lighting.effect != EffectId::DIRECT {
                    editor.switched_from = Some(doc.lighting.effect.effect().name());
                    doc.lighting.effect = EffectId::DIRECT;
                }
            }
        }
        Tool::Erase => {
            doc.matrix.painted.remove(&cell);
        }
        Tool::Pick => {
            editor.paint = doc.key_colour(cell.0, cell.1);
            editor.tool = Tool::Paint;
        }
    }
}

fn canvas(
    ui: &mut Ui,
    device: &DeviceDef,
    doc: &mut Document,
    editor: &mut Editor,
    history: &mut History,
    unit: f32,
    roomy: bool,
) {
    let p = palette(ui.ctx());
    if doc.lighting.effect != EffectId::DIRECT {
        editor.switched_from = None;
        effect_notice(ui, doc);
        ui.add_space(if roomy { space::MD } else { space::SM });
    } else if let Some(from) = editor.switched_from {
        switched_notice(ui, from);
        ui.add_space(if roomy { space::MD } else { space::SM });
    }
    card(ui, |ui| {
        let snapshot = doc.clone();
        let painted = snapshot.matrix.painted.len();
        let preview = KeyboardPreview {
            device,
            key_colour: &|rect| snapshot.key_colour(rect.row, rect.key.col),
            underglow_colour: &|side: Side, index| {
                snapshot
                    .lightbar
                    .custom
                    .get(&(side, index))
                    .copied()
                    .unwrap_or_else(|| snapshot.base_colour())
            },
            brightness: 1.0,
            description: format!(
                "Keyboard editor: {painted} of {} keys painted. Arrow keys move between keys; Space applies the tool.",
                total_keys(device)
            ),
            max_unit: unit,
        };
        let focused_before = ui.memory(|memory| memory.has_focus(Id::new("matrix-canvas")));
        let options = CanvasOptions {
            sense: Sense::click_and_drag(),
            marker: if focused_before { editor.cursor } else { None },
            tooltip: false,
        };
        let output = keyboard_canvas(ui, &preview, &options);
        let response = &output.response;

        if response.hovered() {
            ui.ctx().set_cursor_icon(match editor.tool {
                Tool::Paint | Tool::Pick => CursorIcon::Crosshair,
                Tool::Erase => CursorIcon::Default,
            });
        }

        // Pointer strokes.
        let (pressed, down, secondary_down) = ui.input(|input| {
            (
                input.pointer.primary_pressed() || input.pointer.secondary_pressed(),
                input.pointer.primary_down() || input.pointer.secondary_down(),
                input.pointer.secondary_down(),
            )
        });
        if pressed && response.hovered() {
            history.record(&Snapshot::of(doc));
            editor.stroking = true;
            editor.last_cell = None;
            editor.last_pos = None;
            response.request_focus();
        }
        if !down {
            editor.stroking = false;
            editor.last_cell = None;
            editor.last_pos = None;
        }
        if editor.stroking
            && let Some(now) = response
                .interact_pointer_pos()
                .or_else(|| response.hover_pos())
        {
            // A fast drag can cross several keys between two frames, so test
            // points along the path, not only where the pointer ended up.
            let start = editor.last_pos.unwrap_or(now);
            let step = (output.geometry.unit() / 3.0).max(2.0);
            let samples = ((now - start).length() / step).ceil().max(1.0) as usize;
            let tool = if secondary_down {
                Tool::Erase
            } else {
                editor.tool
            };
            for i in 0..=samples {
                let at = start + (now - start) * (i as f32 / samples as f32);
                let Some(key) = output.geometry.key_at(device, at) else {
                    continue;
                };
                let cell = (key.row, key.col);
                if editor.last_cell == Some(cell) {
                    continue;
                }
                apply_tool(doc, editor, tool, cell);
                editor.cursor = Some(cell);
                editor.last_cell = Some(cell);
                if tool == Tool::Pick {
                    editor.stroking = false;
                    break;
                }
            }
            editor.last_pos = Some(now);
        }

        // Keyboard use: arrows move the cursor, Space or Enter applies the tool.
        if response.has_focus() {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    response.id,
                    EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..EventFilter::default()
                    },
                );
            });
            let first = device.key_rects().next().map(|r| (r.row, r.key.col));
            let cursor = editor.cursor.or(first);
            if let Some(mut cell) = cursor {
                let moved = ui.input(|input| {
                    [
                        (Key::ArrowLeft, Step::Left),
                        (Key::ArrowRight, Step::Right),
                        (Key::ArrowUp, Step::Up),
                        (Key::ArrowDown, Step::Down),
                    ]
                    .into_iter()
                    .find(|(key, _)| input.key_pressed(*key))
                    .map(|(_, step)| step)
                });
                if let Some(step) = moved {
                    cell = neighbour(device, cell, step);
                }
                let act = ui
                    .input(|input| input.key_pressed(Key::Space) || input.key_pressed(Key::Enter));
                if act {
                    history.record(&Snapshot::of(doc));
                    apply_tool(doc, editor, editor.tool, cell);
                }
                editor.cursor = Some(cell);
            }
        }
        // The press that focused the canvas also leaves a cursor to continue from.
        if response.gained_focus() && editor.cursor.is_none() {
            editor.cursor = device.key_rects().next().map(|r| (r.row, r.key.col));
        }

        ui.add_space(space::SM);
        let line = match &output.hovered {
            Some(key) => format!("{}  {}", key.name, doc.key_colour(key.row, key.col)),
            None => format!("{painted} of {} keys painted", total_keys(device)),
        };
        ui.label(
            RichText::new(line)
                .size(size::CAPTION)
                .color(color(p.text_muted)),
        );
    });
}

/// Painted keys are only sent with the Custom keys effect; say so and offer it.
fn effect_notice(ui: &mut Ui, doc: &mut Document) {
    let p = palette(ui.ctx());
    let name = doc.lighting.effect.effect().name();
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, color(p.border_strong)))
        .corner_radius(egui::CornerRadius::same(crate::theme::tokens::radius::CARD))
        .inner_margin(egui::Margin::symmetric(space::MD as i8, space::SM as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Sides::new().shrink_left().truncate().show(
                ui,
                |ui| {
                    ui.label(
                        RichText::new(format!(
                            "The effect is {}. Painted keys are only sent with Custom keys.",
                            name
                        ))
                        .size(size::BODY)
                        .color(color(p.text)),
                    );
                },
                |ui| {
                    if ui.button("Use Custom keys").clicked() {
                        doc.lighting.effect = EffectId::DIRECT;
                    }
                },
            );
        });
}

/// Say that painting a key changed the effect, so the change is never a surprise.
fn switched_notice(ui: &mut Ui, from: &str) {
    let p = palette(ui.ctx());
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, color(p.border_strong)))
        .corner_radius(egui::CornerRadius::same(crate::theme::tokens::radius::CARD))
        .inner_margin(egui::Margin::symmetric(space::MD as i8, space::SM as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "Switched the effect from {from} to Custom keys, so your painted keys are sent."
                    ))
                    .size(size::BODY)
                    .color(color(p.text)),
                )
                .truncate(),
            );
        });
}

fn field_label(ui: &mut Ui, label: &str) {
    let p = palette(ui.ctx());
    ui.label(RichText::new(label).size(size::BODY).color(color(p.text)));
}

fn caption(ui: &mut Ui, text: &str) {
    let p = palette(ui.ctx());
    ui.label(
        RichText::new(text)
            .size(size::CAPTION)
            .color(color(p.text_muted)),
    );
}

fn inspector(
    ui: &mut Ui,
    device: &DeviceDef,
    doc: &mut Document,
    editor: &mut Editor,
    history: &mut History,
    roomy: bool,
) {
    let p = palette(ui.ctx());
    let group = if roomy { space::LG } else { space::MD };
    card(ui, |ui| {
        section_label(ui, "Paint keys");
        ui.add_space(space::SM);
        segmented(
            ui,
            "tool",
            &mut editor.tool,
            &[
                (Tool::Paint, "Paint"),
                (Tool::Erase, "Erase"),
                (Tool::Pick, "Pick"),
            ],
        );
        caption(
            ui,
            match editor.tool {
                Tool::Paint => "Click or drag over keys. Right-click erases.",
                Tool::Erase => "Click or drag to return keys to the base colour.",
                Tool::Pick => "Click a key to take its colour.",
            },
        );
        ui.add_space(group);

        field_label(ui, "Paint colour");
        let before = editor.paint;
        if colour_field_named(
            ui,
            "paint",
            "Paint colour",
            &mut editor.paint,
            &COLOUR_PRESETS,
        ) {
            if editor.paint == Rgb::BLACK {
                editor.paint = before;
                editor.warning = Some(BLACK_REFUSED);
            } else {
                editor.warning = None;
            }
        }
        ui.add_space(group);

        field_label(ui, "Base colour");
        let before = doc.base_colour();
        let mut base = before;
        if colour_field_named(ui, "base", "Base colour", &mut base, &COLOUR_PRESETS) {
            if base == Rgb::BLACK {
                editor.warning = Some(BLACK_REFUSED);
            } else {
                history.record(&Snapshot::of(doc));
                doc.set_base_colour(base);
                // A painted key that now matches the base is no longer painted.
                doc.matrix.painted.retain(|_, colour| *colour != base);
                editor.warning = None;
            }
        }
        caption(ui, "Keys you don't paint use this colour.");
        if let Some(warning) = editor.warning {
            ui.label(
                RichText::new(warning)
                    .size(size::CAPTION)
                    .color(color(p.error)),
            );
        }
        ui.add_space(group);

        let has_painted = !doc.matrix.painted.is_empty();
        ui.horizontal(|ui| {
            let undo = ui.add_enabled(!history.undo.is_empty(), Button::new("Undo"));
            if undo
                .on_hover_text(ui.ctx().format_shortcut(&UNDO))
                .on_disabled_hover_text("Nothing to undo")
                .clicked()
            {
                history.undo(doc);
            }
            let redo = ui.add_enabled(!history.redo.is_empty(), Button::new("Redo"));
            if redo
                .on_hover_text(ui.ctx().format_shortcut(&REDO))
                .on_disabled_hover_text("Nothing to redo")
                .clicked()
            {
                history.redo(doc);
            }
        });
        ui.horizontal(|ui| {
            let fill = Button::new("Fill all keys");
            if ui
                .add(fill)
                .on_hover_text("Make every key the paint colour")
                .clicked()
            {
                history.record(&Snapshot::of(doc));
                doc.set_base_colour(editor.paint);
                doc.matrix.painted.clear();
            }
            let clear = ui.add_enabled(has_painted, Button::new("Clear painting"));
            if clear
                .on_hover_text("Return every key to the base colour")
                .on_disabled_hover_text("No keys are painted")
                .clicked()
            {
                history.record(&Snapshot::of(doc));
                doc.matrix.painted.clear();
            }
        });
        ui.add_space(space::XS);
        caption(
            ui,
            &format!(
                "{} of {} keys painted",
                doc.matrix.painted.len(),
                total_keys(device)
            ),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device() -> &'static DeviceDef {
        sidewinder_devices::builtin().first().unwrap()
    }

    fn cell_of(label: &str) -> (u8, u8) {
        device()
            .key_rects()
            .find(|r| r.key.label == label)
            .map(|r| (r.row, r.key.col))
            .unwrap()
    }

    #[test]
    fn the_cursor_moves_along_a_row_and_stops_at_the_edges() {
        let esc = cell_of("Esc");
        assert_eq!(neighbour(device(), esc, Step::Left), esc);
        assert_eq!(neighbour(device(), esc, Step::Right), cell_of("F1"));
        assert_eq!(neighbour(device(), cell_of("F1"), Step::Left), esc);
    }

    #[test]
    fn moving_vertically_lands_on_the_nearest_key_and_stops_at_the_top_and_bottom() {
        assert_eq!(
            neighbour(device(), cell_of("Esc"), Step::Up),
            cell_of("Esc")
        );
        let space_bar = cell_of("Space");
        // Space is wide; the key above it is whichever is nearest its centre.
        let above = neighbour(device(), space_bar, Step::Up);
        assert_eq!(above.0, space_bar.0 - 1);
        assert_eq!(neighbour(device(), space_bar, Step::Down), space_bar);
        // Straight down from `Q` is `A`-ish row 3, the key that overlaps its centre.
        assert_eq!(
            neighbour(device(), cell_of("Q"), Step::Down).0,
            cell_of("Q").0 + 1
        );
    }

    #[test]
    fn undo_and_redo_walk_the_history_and_a_new_edit_drops_the_redo_branch() {
        let mut history = History::default();
        let mut doc = Document::default();
        history.record(&Snapshot::of(&doc));
        doc.matrix.painted.insert((0, 1), Rgb::new(255, 0, 0));
        history.record(&Snapshot::of(&doc));
        doc.matrix.painted.insert((0, 2), Rgb::new(0, 255, 0));

        assert!(history.undo(&mut doc));
        assert_eq!(doc.matrix.painted.len(), 1);
        assert!(history.undo(&mut doc));
        assert!(doc.matrix.painted.is_empty());
        assert!(!history.undo(&mut doc));
        assert!(history.redo(&mut doc));
        assert_eq!(doc.matrix.painted.len(), 1);

        history.record(&Snapshot::of(&doc));
        assert!(!history.redo(&mut doc), "a new edit ends the redo branch");
    }

    #[test]
    fn undo_restores_the_base_colour_too() {
        let mut history = History::default();
        let mut doc = Document::default();
        let original = doc.base_colour();
        history.record(&Snapshot::of(&doc));
        doc.set_base_colour(Rgb::new(1, 2, 3));
        assert!(history.undo(&mut doc));
        assert_eq!(doc.base_colour(), original);
        assert!(history.redo(&mut doc));
        assert_eq!(doc.base_colour(), Rgb::new(1, 2, 3));
    }

    #[test]
    fn painting_the_base_colour_unpaints_the_key() {
        let mut doc = Document::default();
        let mut editor = Editor {
            paint: Rgb::new(255, 0, 0),
            ..Editor::default()
        };
        apply_tool(&mut doc, &mut editor, Tool::Paint, (0, 1));
        assert_eq!(doc.key_colour(0, 1), Rgb::new(255, 0, 0));
        editor.paint = doc.base_colour();
        apply_tool(&mut doc, &mut editor, Tool::Paint, (0, 1));
        assert!(doc.matrix.painted.is_empty());
    }

    #[test]
    fn picking_takes_the_key_colour_and_switches_back_to_paint() {
        let mut doc = Document::default();
        doc.matrix.painted.insert((1, 1), Rgb::new(10, 20, 30));
        let mut editor = Editor {
            tool: Tool::Pick,
            ..Editor::default()
        };
        apply_tool(&mut doc, &mut editor, Tool::Pick, (1, 1));
        assert_eq!(editor.paint, Rgb::new(10, 20, 30));
        assert_eq!(editor.tool, Tool::Paint);
    }
}
