// SPDX-License-Identifier: GPL-2.0-or-later
//! The Profiles screen: save, load and manage lighting profiles.
//!
//! A profile is a name and a whole [`Document`]. The list is on the left, the
//! chosen profile on the right with a live preview of its keyboard. Profiles
//! live in memory only; nothing is written to disk or sent to the keyboard.

use egui::{
    Align, Button, Color32, Context, EventFilter, Id, Key, Layout, Pos2, Rect, RichText, Sense,
    Shape, Stroke, TextEdit, TextStyle, Ui, Vec2,
};
use sidewinder_core::{DeviceDef, Rgb};

use super::Outcome;
use crate::model::{Document, Settings};
use crate::preview::{card_stops, layout};
use crate::theme::tokens::{size, space};
use crate::theme::{color, palette, semibold};
use crate::widgets::{
    LIST_ROW_HEIGHT, card, document_preview, list_row, primary_button, section_label, status_tag,
};
use sidewinder_engine::{EffectId, ParamKind, Params, Value};

const CONTENT_MAX_WIDTH: f32 = 1240.0;
/// From this content width the list and the detail pane sit side by side.
const WIDE_FROM: f32 = 700.0;
/// From this viewport height there is room for bigger spacing and keyboard.
const ROOMY_FROM: f32 = 800.0;
/// Narrowest list column in the side-by-side layout.
const LIST_MIN_WIDTH: f32 = 280.0;
const KEY_UNIT: f32 = 32.0;
const KEY_UNIT_ROOMY: f32 = 34.0;
/// Longest profile name, in characters.
const NAME_LIMIT: usize = 40;
/// How long the notice (and its Undo) stays in the title row.
const NOTICE_SECS: f64 = 8.0;
/// Height of the title row, so a notice with a button never shifts the page.
const TITLE_ROW_HEIGHT: f32 = 32.0;
/// List height when the columns are stacked and the page scrolls anyway.
const STACKED_LIST_HEIGHT: f32 = 4.5 * (LIST_ROW_HEIGHT + space::XS);
const MIN_LIST_HEIGHT: f32 = 2.0 * (LIST_ROW_HEIGHT + space::XS);
const FACT_HEIGHT: f32 = 38.0;
const FIELD_HEIGHT: f32 = 32.0;
/// Pane width from which facts go four to a row.
const FOUR_FACTS_FROM: f32 = 480.0;

const EMPTY_NAME: &str = "Give the profile a name.";
const DUPLICATE_NAME: &str = "A profile with that name already exists.";
const LONG_NAME: &str = "Use 40 characters or fewer.";

/// A saved set of lighting settings.
#[derive(Debug, Clone)]
struct Profile {
    id: u64,
    name: String,
    doc: Document,
}

/// A rename in progress, in the detail pane.
#[derive(Debug)]
struct Rename {
    id: u64,
    text: String,
    /// The field has not had focus yet.
    fresh: bool,
}

/// A short message in the title row, with an optional way back.
#[derive(Debug)]
struct Notice {
    text: String,
    undo: Option<(u64, Document)>,
    at: f64,
}

/// What the Profiles screen remembers between frames.
#[derive(Debug)]
pub struct ProfilesState {
    profiles: Vec<Profile>,
    next_id: u64,
    selected: u64,
    new_name: String,
    /// The user tried to save with an empty name, so the error shows.
    attempted: bool,
    rename: Option<Rename>,
    delete: Option<Delete>,
    notice: Option<Notice>,
    /// Give this row keyboard focus on the next frame it is drawn.
    focus_row: Option<u64>,
    /// Scroll this row into view once.
    scroll_to: Option<u64>,
    /// The profile last loaded, saved or updated. When several profiles are
    /// identical, this is the one marked Active.
    last_used: Option<u64>,
}

/// The delete dialog while it is open.
#[derive(Debug)]
struct Delete {
    id: u64,
    /// The button that opened it, which gets focus back on cancel.
    opener: Id,
    fresh: bool,
}

impl Default for ProfilesState {
    /// The four profiles the old app shipped with.
    fn default() -> Self {
        let seed = |effect: EffectId, brightness: u8, change: &dyn Fn(&mut Params)| {
            let mut lighting = Settings {
                effect,
                brightness,
                ..Settings::default()
            };
            change(&mut lighting.params);
            Document {
                lighting,
                ..Document::default()
            }
        };
        let colour = |hex: &str| Value::Colour(hex.parse::<Rgb>().expect("seed colours are valid"));
        let docs = [
            (
                "Allie Daily",
                seed(EffectId::STATIC, 72, &|p| {
                    p.set("colour", colour("#00d5ff"))
                }),
            ),
            (
                "Night Desk",
                seed(EffectId::BREATHING, 35, &|p| {
                    p.set("colour", colour("#a78bfa"));
                    p.set("colour2", colour("#ff375f"));
                }),
            ),
            (
                "Focus Wave",
                seed(EffectId::WAVE, 55, &|p| p.set("speed", Value::Int(56))),
            ),
            ("Allie's Rainbow", seed(EffectId::SPECTRUM, 100, &|_| {})),
        ];
        let profiles: Vec<Profile> = docs
            .into_iter()
            .zip(1..)
            .map(|((name, doc), id)| Profile {
                id,
                name: name.to_owned(),
                doc: sanitised(&doc),
            })
            .collect();
        Self {
            selected: profiles[0].id,
            next_id: profiles.len() as u64 + 1,
            profiles,
            new_name: String::new(),
            attempted: false,
            rename: None,
            delete: None,
            notice: None,
            focus_row: None,
            scroll_to: None,
            last_used: None,
        }
    }
}

/// A profile can never be too dark to see or hold a black colour: the engine's
/// safety rules are applied to anything stored.
fn sanitised(doc: &Document) -> Document {
    let mut doc = doc.clone();
    let mut overrides = doc.overrides();
    sidewinder_engine::sanitize(&mut doc.lighting, &mut overrides);
    doc.matrix.painted = overrides.keys;
    doc.lightbar.custom = overrides.underglow;
    doc
}

impl ProfilesState {
    fn index_of(&self, id: u64) -> Option<usize> {
        self.profiles.iter().position(|p| p.id == id)
    }

    fn selected_index(&self) -> usize {
        self.index_of(self.selected).unwrap_or(0)
    }

    /// Check a name for a new or renamed profile; `ignoring` is the profile
    /// being renamed, which may keep or re-case its own name.
    fn check_name(&self, text: &str, ignoring: Option<u64>) -> Result<String, &'static str> {
        let name = text.trim();
        if name.is_empty() {
            return Err(EMPTY_NAME);
        }
        if name.chars().count() > NAME_LIMIT {
            return Err(LONG_NAME);
        }
        let key = name.to_lowercase();
        let taken = self
            .profiles
            .iter()
            .any(|p| Some(p.id) != ignoring && p.name.to_lowercase() == key);
        if taken {
            return Err(DUPLICATE_NAME);
        }
        Ok(name.to_owned())
    }

    /// The profile the keyboard is showing, if any: one whose document equals
    /// `applied`, preferring the one used last.
    fn active(&self, applied: &Document) -> Option<u64> {
        let same = |p: &&Profile| p.doc == *applied;
        self.profiles
            .iter()
            .filter(same)
            .find(|p| Some(p.id) == self.last_used)
            .or_else(|| self.profiles.iter().find(same))
            .map(|p| p.id)
    }

    fn select(&mut self, id: u64) {
        if self.selected != id {
            self.selected = id;
            self.rename = None;
        }
    }

    /// Append a profile and select it.
    fn add(&mut self, name: String, doc: &Document) {
        let id = self.next_id;
        self.next_id += 1;
        self.profiles.push(Profile {
            id,
            name,
            doc: sanitised(doc),
        });
        self.select(id);
        self.last_used = Some(id);
        self.scroll_to = Some(id);
        self.focus_row = None;
    }

    /// "Night Desk" -> "Night Desk copy" -> "Night Desk copy 2", within the
    /// name limit.
    fn copy_name(&self, name: &str) -> String {
        (1..)
            .map(|n| {
                let suffix = if n == 1 {
                    " copy".to_owned()
                } else {
                    format!(" copy {n}")
                };
                let keep = NAME_LIMIT - suffix.chars().count();
                let base: String = name.chars().take(keep).collect();
                format!("{}{suffix}", base.trim_end())
            })
            .find(|candidate| self.check_name(candidate, None).is_ok())
            .expect("an unused name exists")
    }

    fn notify(&mut self, text: String, undo: Option<(u64, Document)>, now: f64) {
        self.notice = Some(Notice {
            text,
            undo,
            at: now,
        });
    }

    /// Drop an expired notice and wake the screen when the next one expires.
    fn tick(&mut self, ctx: &Context) {
        let now = ctx.input(|input| input.time);
        match &self.notice {
            Some(notice) if now - notice.at >= NOTICE_SECS => self.notice = None,
            Some(notice) => {
                let left = NOTICE_SECS - (now - notice.at);
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
            None => {}
        }
    }
}

/// What the user asked for in the detail pane.
enum Act {
    Use(u64),
    Update(u64),
    Duplicate(u64),
    BeginRename(u64),
    CommitRename,
    CancelRename,
    AskDelete(u64, Id),
}

/// Where the page starts and how tall the window leaves it.
struct Page {
    top: f32,
    height: f32,
}

/// Draw the screen. `doc` is the draft being edited; `applied` is what the
/// keyboard currently shows. The page fits without scrolling at common desktop
/// sizes; the list scrolls inside its own card when it has more profiles than
/// fit, and only a whole-page overflow is reported in the outcome.
pub fn show(
    ui: &mut Ui,
    state: &mut ProfilesState,
    doc: &mut Document,
    applied: &Document,
    device: &DeviceDef,
) -> Outcome {
    state.tick(ui.ctx());
    let engine_layout = layout(ui.ctx(), device);
    ui.data_mut(|data| data.insert_temp(layout_id(), engine_layout));
    let height = ui.available_height();
    let mut apply = false;
    let output = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let page = Page {
                top: ui.cursor().top(),
                height,
            };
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
                        apply = content(ui, state, doc, applied, device, &page);
                    },
                );
            });
        });
    delete_dialog(ui.ctx(), state);
    Outcome {
        overflows: output.content_size.y > output.inner_rect.height() + 0.5,
        apply,
    }
}

/// Lay out `add` in a column of exactly `width`.
fn column<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        add(ui)
    })
    .inner
}

fn content(
    ui: &mut Ui,
    state: &mut ProfilesState,
    doc: &mut Document,
    applied: &Document,
    device: &DeviceDef,
    page: &Page,
) -> bool {
    ui.add_space(space::LG);
    title_row(ui, state);
    ui.add_space(space::LG);

    let roomy = page.height >= ROOMY_FROM;
    let gap = if roomy { space::XL } else { space::LG };
    let unit = if roomy { KEY_UNIT_ROOMY } else { KEY_UNIT };
    let remaining = page.height - (ui.cursor().top() - page.top) - space::XL;
    let available = ui.available_width();
    let act = if available >= WIDE_FROM {
        let left = ((available - gap) * 0.4).round().max(LIST_MIN_WIDTH);
        let right = available - gap - left;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            column(ui, left, |ui| {
                left_column(ui, state, doc, applied, Some(remaining), gap);
            });
            column(ui, right, |ui| {
                detail(ui, state, doc, applied, device, unit)
            })
        })
        .inner
    } else {
        left_column(ui, state, doc, applied, None, gap);
        ui.add_space(gap);
        detail(ui, state, doc, applied, device, unit)
    };
    if available < WIDE_FROM {
        ui.add_space(super::PAGE_BOTTOM);
    }
    match act {
        Some(act) => perform(ui.ctx(), state, doc, act),
        None => false,
    }
}

/// Apply what the user asked for. Returns true when the document should be
/// sent to the keyboard now.
fn perform(ctx: &Context, state: &mut ProfilesState, doc: &mut Document, act: Act) -> bool {
    let now = ctx.input(|input| input.time);
    ctx.request_repaint();
    match act {
        Act::Use(id) => {
            if let Some(index) = state.index_of(id) {
                *doc = state.profiles[index].doc.clone();
                state.last_used = Some(id);
                return true;
            }
        }
        Act::Update(id) => {
            if let Some(index) = state.index_of(id) {
                let name = state.profiles[index].name.clone();
                let before = std::mem::replace(&mut state.profiles[index].doc, sanitised(doc));
                state.last_used = Some(id);
                state.notify(
                    format!("Updated “{name}” from your current settings."),
                    Some((id, before)),
                    now,
                );
            }
        }
        Act::Duplicate(id) => {
            if let Some(index) = state.index_of(id) {
                let name = state.copy_name(&state.profiles[index].name);
                let source = state.profiles[index].doc.clone();
                state.notify(format!("Duplicated as “{name}”."), None, now);
                state.add(name, &source);
            }
        }
        Act::BeginRename(id) => {
            if let Some(index) = state.index_of(id) {
                state.rename = Some(Rename {
                    id,
                    text: state.profiles[index].name.clone(),
                    fresh: true,
                });
            }
        }
        Act::CommitRename => {
            if let Some(rename) = state.rename.take() {
                match state.check_name(&rename.text, Some(rename.id)) {
                    Ok(name) => {
                        if let Some(index) = state.index_of(rename.id) {
                            state.profiles[index].name = name;
                        }
                        state.focus_row = Some(rename.id);
                    }
                    Err(_) => state.rename = Some(rename),
                }
            }
        }
        Act::CancelRename => {
            if let Some(rename) = state.rename.take() {
                state.focus_row = Some(rename.id);
            }
        }
        Act::AskDelete(id, opener) => {
            state.delete = Some(Delete {
                id,
                opener,
                fresh: true,
            });
        }
    }
    false
}

/// The measured width of a default button with this label.
fn button_width(ui: &Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), semibold(size::BODY), Color32::PLACEHOLDER)
        .size()
        .x
        + space::MD * 2.0
}

fn caption(ui: &mut Ui, text: &str) {
    let p = palette(ui.ctx());
    ui.label(
        RichText::new(text)
            .size(size::CAPTION)
            .color(color(p.text_muted)),
    );
}

/// An error under the field it belongs to.
fn field_error(ui: &mut Ui, text: &str) {
    let p = palette(ui.ctx());
    ui.add_space(space::XS);
    ui.label(
        RichText::new(text)
            .size(size::CAPTION)
            .color(color(p.error)),
    );
}

/// A row of a text field and `N` buttons, in exact rectangles from the left:
/// the field takes what the buttons leave, the buttons sit at the right edge,
/// each as wide as its label needs.
fn field_row<const N: usize>(ui: &mut Ui, labels: [&str; N]) -> (Rect, [Rect; N]) {
    let gap = space::SM;
    let widths = labels.map(|label| button_width(ui, label));
    let (row, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), FIELD_HEIGHT),
        Sense::hover(),
    );
    let mut right = row.right();
    let mut buttons = [Rect::NOTHING; N];
    for (rect, width) in buttons.iter_mut().zip(widths).rev() {
        *rect = Rect::from_min_max(
            Pos2::new(right - width, row.top()),
            Pos2::new(right, row.bottom()),
        );
        right -= width + gap;
    }
    let field = Rect::from_min_max(
        row.min,
        Pos2::new((right).max(row.left() + 96.0), row.bottom()),
    );
    (field, buttons)
}

/// A single-line text field filling `rect`.
fn name_field(ui: &mut Ui, rect: Rect, id: Id, text: &mut String) -> egui::Response {
    ui.put(
        rect,
        TextEdit::singleline(text)
            .id(id)
            .desired_width(rect.width())
            .hint_text("Profile name")
            .margin(Vec2::new(space::SM, 6.0)),
    )
}

/// The red outline of a field with an error.
fn error_outline(ui: &Ui, response: &egui::Response) {
    let p = palette(ui.ctx());
    ui.painter().rect_stroke(
        response.rect,
        egui::CornerRadius::same(crate::theme::tokens::radius::CONTROL),
        Stroke::new(1.5, color(p.error)),
        egui::StrokeKind::Outside,
    );
}

/// The screen title, with the latest message (and its Undo) on the right.
fn title_row(ui: &mut Ui, state: &mut ProfilesState) {
    let p = palette(ui.ctx());
    let mut undo = false;
    ui.scope(|ui| {
        ui.set_min_height(TITLE_ROW_HEIGHT);
        egui::Sides::new().shrink_left().truncate().show(
            ui,
            |ui| {
                ui.label(
                    RichText::new("Profiles")
                        .text_style(TextStyle::Heading)
                        .color(color(p.text)),
                );
            },
            |ui| {
                if let Some(notice) = &state.notice {
                    if notice.undo.is_some() {
                        undo = ui.button("Undo").clicked();
                    }
                    if notice.undo.is_some() {
                        ui.add_space(space::SM);
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(&notice.text)
                                .size(size::BODY)
                                .color(color(p.text)),
                        )
                        .truncate(),
                    );
                }
            },
        );
    });
    if undo
        && let Some(notice) = state.notice.take()
        && let Some((id, before)) = notice.undo
        && let Some(index) = state.index_of(id)
    {
        let now = ui.input(|input| input.time);
        let name = state.profiles[index].name.clone();
        state.profiles[index].doc = before;
        state.notify(format!("Restored “{name}”."), None, now);
        ui.ctx().request_repaint();
    }
}

fn left_column(
    ui: &mut Ui,
    state: &mut ProfilesState,
    doc: &Document,
    applied: &Document,
    budget: Option<f32>,
    gap: f32,
) {
    let column_top = ui.cursor().top();
    new_profile(ui, state, doc);
    ui.add_space(gap);
    list(
        ui,
        state,
        applied,
        budget.map(|remaining| (column_top, remaining)),
    );
}

/// The form that saves the current settings as a new profile.
fn new_profile(ui: &mut Ui, state: &mut ProfilesState, doc: &Document) {
    card(ui, |ui| {
        section_label(ui, "Save as a new profile");
        caption(
            ui,
            "Stores the effect, colours and brightness you have now.",
        );
        ui.add_space(space::SM);

        let error = if state.new_name.trim().is_empty() {
            state.attempted.then_some(EMPTY_NAME)
        } else {
            state.check_name(&state.new_name, None).err()
        };
        let mut submit = false;
        let (field, [save]) = field_row(ui, ["Save profile"]);
        let response = name_field(ui, field, ui.id().with("new-name"), &mut state.new_name);
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_label("New profile name");
        });
        if response.changed() {
            state.attempted = false;
        }
        if error.is_some() {
            error_outline(ui, &response);
        }
        if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
            submit = true;
            response.request_focus();
        }
        if ui.put(save, Button::new("Save profile")).clicked() {
            submit = true;
        }
        if let Some(error) = error {
            field_error(ui, error);
        }
        if submit {
            match state.check_name(&state.new_name, None) {
                Ok(name) => {
                    let now = ui.input(|input| input.time);
                    state.notify(format!("Saved “{name}”."), None, now);
                    state.add(name, doc);
                    state.new_name.clear();
                    state.attempted = false;
                    ui.ctx().request_repaint();
                }
                Err(_) => state.attempted = true,
            }
        }
    });
}

/// The colours a profile's row shows.
fn stops(ui: &Ui, doc: &Document) -> Vec<Rgb> {
    if doc.lighting.effect.effect().accepts_key_overrides() {
        let mut stops = vec![doc.base_colour()];
        for colour in doc.matrix.painted.values() {
            if stops.len() < 6 && !stops.contains(colour) {
                stops.push(*colour);
            }
        }
        stops
    } else {
        let layout = ui
            .data(|data| data.get_temp::<std::sync::Arc<sidewinder_engine::Layout>>(layout_id()))
            .expect("show() stores the layout before the list draws");
        card_stops(&layout, doc.lighting.effect.effect(), &doc.lighting.params).to_vec()
    }
}

fn layout_id() -> Id {
    Id::new("profiles-layout")
}

/// "Static, 72%".
fn summary(doc: &Document) -> String {
    format!(
        "{}, {}%",
        doc.lighting.effect.effect().name(),
        doc.lighting.brightness
    )
}

fn list(ui: &mut Ui, state: &mut ProfilesState, applied: &Document, budget: Option<(f32, f32)>) {
    card(ui, |ui| {
        let count = state.profiles.len();
        egui::Sides::new().shrink_left().truncate().show(
            ui,
            |ui| section_label(ui, "Saved profiles"),
            |ui| {
                caption(
                    ui,
                    &format!(
                        "{count} {}",
                        if count == 1 { "profile" } else { "profiles" }
                    ),
                )
            },
        );
        ui.add_space(space::SM);
        let max_height = match budget {
            Some((column_top, remaining)) => {
                remaining - (ui.cursor().top() - column_top) - space::LG
            }
            None => STACKED_LIST_HEIGHT,
        }
        .max(MIN_LIST_HEIGHT);

        let mut picked = None;
        let mut moved = None;
        ui.scope(|ui| {
            ui.spacing_mut().scroll.floating = false;
            ui.spacing_mut().item_spacing.y = space::XS;
            // The column was laid out with no height of its own.
            ui.set_max_height(max_height);
            egui::ScrollArea::vertical()
                .id_salt("profile-list")
                .max_height(max_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let mut ids = Vec::with_capacity(count);
                    let mut focused = None;
                    let active_id = state.active(applied);
                    for (index, profile) in state.profiles.iter().enumerate() {
                        let selected = profile.id == state.selected;
                        let active = active_id == Some(profile.id);
                        let response = list_row(
                            ui,
                            profile.id,
                            &profile.name,
                            &summary(&profile.doc),
                            &stops(ui, &profile.doc),
                            active.then_some("Active"),
                            selected,
                        );
                        if response.clicked() {
                            picked = Some(profile.id);
                        }
                        if response.has_focus() {
                            focused = Some(index);
                        }
                        if state.scroll_to == Some(profile.id) {
                            response.scroll_to_me(None);
                        }
                        if state.focus_row == Some(profile.id) {
                            response.request_focus();
                        }
                        ids.push(response.id);
                    }
                    if let Some(index) = focused {
                        moved = row_keys(ui, &ids, index).map(|to| state.profiles[to].id);
                    }
                });
        });
        state.scroll_to = None;
        state.focus_row = None;
        if let Some(id) = picked.or(moved) {
            state.select(id);
            state.focus_row = Some(id);
            state.scroll_to = Some(id);
            ui.ctx().request_repaint();
        }
    });
}

/// Up, Down, Home and End on the focused row. Returns the row to move to.
fn row_keys(ui: &Ui, ids: &[Id], focused: usize) -> Option<usize> {
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            ids[focused],
            EventFilter {
                vertical_arrows: true,
                ..EventFilter::default()
            },
        );
    });
    let last = ids.len() - 1;
    let target = ui.input(|input| {
        if input.key_pressed(Key::ArrowDown) {
            Some((focused + 1).min(last))
        } else if input.key_pressed(Key::ArrowUp) {
            Some(focused.saturating_sub(1))
        } else if input.key_pressed(Key::Home) {
            Some(0)
        } else if input.key_pressed(Key::End) {
            Some(last)
        } else {
            None
        }
    });
    target.filter(|&to| to != focused)
}

/// One fact about a profile.
enum Fact {
    Text(String),
    Colour(Rgb),
}

/// The facts worth showing for a profile, in reading order. Parameters come
/// from the effect's own specs, so a new effect needs nothing here.
fn facts(doc: &Document) -> Vec<(&'static str, Fact)> {
    let state = &doc.lighting;
    let effect = state.effect.effect();
    let mut facts = vec![
        ("Effect", Fact::Text(effect.name().to_owned())),
        ("Brightness", Fact::Text(format!("{}%", state.brightness))),
    ];
    if effect.accepts_key_overrides() {
        facts.push((
            "Painted keys",
            Fact::Text(doc.matrix.painted.len().to_string()),
        ));
    }
    for spec in effect.params() {
        let fact = match (spec.kind, state.params.value(spec)) {
            (_, Value::Colour(colour)) => Fact::Colour(colour),
            (ParamKind::Slider { unit, .. }, Value::Int(n)) => Fact::Text(format!("{n}{unit}")),
            (ParamKind::Choice { options, .. }, Value::Choice(id)) => Fact::Text(
                options
                    .iter()
                    .find(|o| o.id == id)
                    .map_or(id, |o| o.label)
                    .to_owned(),
            ),
            (_, Value::Toggle(on)) => Fact::Text(if on { "On" } else { "Off" }.to_owned()),
            _ => continue,
        };
        facts.push((spec.label, fact));
    }
    if effect.accepts_underglow_overrides() && !doc.lightbar.custom.is_empty() {
        let n = doc.lightbar.custom.len();
        facts.push((
            "Underglow",
            Fact::Text(format!(
                "Custom, {n} {}",
                if n == 1 { "LED" } else { "LEDs" }
            )),
        ));
    }
    facts
}

/// Facts per row: four when the pane is wide enough, else three.
fn fact_columns(width: f32) -> usize {
    if width >= FOUR_FACTS_FROM { 4 } else { 3 }
}

fn show_facts(ui: &mut Ui, state: &ProfilesState, doc: &Document) {
    let p = palette(ui.ctx());
    let gap = space::SM;
    let columns = fact_columns(ui.available_width());
    let width = (ui.available_width() - gap * (columns as f32 - 1.0)) / columns as f32;
    // Room for the profile with the most facts, so choosing another profile
    // never moves the buttons below.
    let rows = state
        .profiles
        .iter()
        .map(|p| facts(&p.doc).len().div_ceil(columns))
        .max()
        .unwrap_or(1)
        .max(1);
    ui.scope(|ui| {
        ui.set_min_height(FACT_HEIGHT * rows as f32 + gap * (rows as f32 - 1.0));
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for row in facts(doc).chunks(columns) {
            ui.horizontal_top(|ui| {
                for (label, fact) in row {
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, FACT_HEIGHT),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_min_size(Vec2::new(width, FACT_HEIGHT));
                            ui.spacing_mut().item_spacing.y = 2.0;
                            caption(ui, label);
                            match fact {
                                Fact::Text(text) => {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(text)
                                                .size(size::BODY)
                                                .color(color(p.text)),
                                        )
                                        .truncate(),
                                    );
                                }
                                Fact::Colour(rgb) => swatch(ui, *rgb),
                            }
                        },
                    );
                }
            });
        }
    });
}

/// A colour as a dot and its hex code.
fn swatch(ui: &mut Ui, rgb: Rgb) {
    let p = palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::SM;
        ui.spacing_mut().interact_size.y = 20.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        ui.painter()
            .add(Shape::circle_filled(rect.center(), 8.0, color(rgb)));
        ui.painter().add(Shape::circle_stroke(
            rect.center(),
            8.0,
            Stroke::new(1.0, color(p.border_strong)),
        ));
        ui.label(
            RichText::new(rgb.to_string())
                .size(size::BODY)
                .color(color(p.text)),
        );
    });
}

/// The chosen profile: name and management buttons, preview, facts and the
/// two ways to load or change it.
fn detail(
    ui: &mut Ui,
    state: &mut ProfilesState,
    doc: &Document,
    applied: &Document,
    device: &DeviceDef,
    unit: f32,
) -> Option<Act> {
    let p = palette(ui.ctx());
    let profile = &state.profiles[state.selected_index()];
    let only_one = state.profiles.len() == 1;
    let active = state.active(applied) == Some(profile.id);
    let mut act = None;
    let mut rename = state.rename.take();
    let rename_error = rename
        .as_ref()
        .and_then(|r| state.check_name(&r.text, Some(r.id)).err());
    card(ui, |ui| {
        if let Some(rename) = rename.as_mut() {
            act = rename_header(ui, rename, rename_error);
        } else {
            act = header(ui, profile, active, only_one);
        }
        ui.add_space(space::MD);
        document_preview(ui, device, &profile.doc, unit);
        ui.add_space(space::MD);
        show_facts(ui, state, &profile.doc);
        ui.add_space(space::MD);

        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, "Use profile")
                .on_hover_text("Load these settings and send them to the keyboard.")
                .clicked()
            {
                act = Some(Act::Use(profile.id));
            }
            let same = sanitised(doc) == profile.doc;
            let update = ui.add_enabled(!same, Button::new("Update from current settings"));
            if update
                .on_hover_text(
                    "Replace this profile with the settings you have now. You can undo it for a few seconds.",
                )
                .on_disabled_hover_text("This profile already matches your current settings.")
                .clicked()
            {
                act = Some(Act::Update(profile.id));
            }
        });
        if *doc != *applied && *doc != profile.doc {
            ui.add_space(space::XS);
            ui.label(
                RichText::new("Using a profile replaces the changes you have not applied yet.")
                    .size(size::CAPTION)
                    .color(color(p.text_muted)),
            );
        }
    });
    state.rename = rename;
    act
}

/// Name, the Active tag and the Rename, Duplicate and Delete buttons.
fn header(ui: &mut Ui, profile: &Profile, active: bool, only_one: bool) -> Option<Act> {
    let p = palette(ui.ctx());
    let mut act = None;
    let spacing = space::SM;
    let widths = ["Rename", "Duplicate", "Delete"].map(|text| button_width(ui, text));
    let buttons = widths.iter().sum::<f32>() + spacing * 2.0;
    let chip_width = if active {
        ui.painter()
            .layout_no_wrap(
                "Active".to_owned(),
                semibold(size::CAPTION),
                Color32::PLACEHOLDER,
            )
            .size()
            .x
            + 22.0
            + spacing
    } else {
        0.0
    };
    let stacked = ui.available_width() < buttons + chip_width + 120.0;
    let name = |ui: &mut Ui, width: f32| {
        ui.allocate_ui_with_layout(
            Vec2::new(width, TITLE_ROW_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_height(TITLE_ROW_HEIGHT);
                ui.spacing_mut().item_spacing.x = spacing;
                ui.scope(|ui| {
                    ui.set_max_width((width - chip_width).max(0.0));
                    ui.add(
                        egui::Label::new(
                            RichText::new(&profile.name)
                                .text_style(crate::theme::subtitle())
                                .color(color(p.text)),
                        )
                        .truncate(),
                    );
                });
                if active {
                    status_tag(ui, "Active");
                }
            },
        );
    };
    let mut buttons_ui = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = spacing;
        if ui.button("Rename").clicked() {
            act = Some(Act::BeginRename(profile.id));
        }
        if ui.button("Duplicate").clicked() {
            act = Some(Act::Duplicate(profile.id));
        }
        let delete = ui.add_enabled(!only_one, Button::new("Delete"));
        let delete_id = delete.id;
        if delete
            .on_disabled_hover_text(
                "Keep at least one profile. Save a new one before deleting this one.",
            )
            .clicked()
        {
            act = Some(Act::AskDelete(profile.id, delete_id));
        }
    };
    if stacked {
        name(ui, ui.available_width());
        ui.horizontal(&mut buttons_ui);
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = spacing;
            name(ui, ui.available_width() - buttons - spacing);
            buttons_ui(ui);
        });
    }
    act
}

/// The header while the name is being edited: Enter accepts, Escape cancels.
fn rename_header(ui: &mut Ui, rename: &mut Rename, error: Option<&'static str>) -> Option<Act> {
    let mut act = None;
    let (field, [save, cancel]) = field_row(ui, ["Save name", "Cancel"]);
    let response = name_field(
        ui,
        field,
        ui.id().with(("rename", rename.id)),
        &mut rename.text,
    );
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label("Profile name");
    });
    if rename.fresh {
        response.request_focus();
        rename.fresh = false;
    }
    if error.is_some() {
        error_outline(ui, &response);
    }
    let pressed = |key| ui.input(|input| input.key_pressed(key));
    if response.lost_focus() && pressed(Key::Escape) {
        act = Some(Act::CancelRename);
    } else if response.lost_focus() && pressed(Key::Enter) {
        if error.is_none() {
            act = Some(Act::CommitRename);
        } else {
            response.request_focus();
        }
    }
    let accept = ui.add_enabled_ui(error.is_none(), |ui| ui.put(save, Button::new("Save name")));
    if accept.inner.clicked() {
        act = Some(Act::CommitRename);
    }
    if ui.put(cancel, Button::new("Cancel")).clicked() {
        act = Some(Act::CancelRename);
    }
    if let Some(error) = error {
        field_error(ui, error);
    }
    act
}

/// The confirmation for deleting a profile. Escape, the backdrop and Cancel
/// close it without deleting.
fn delete_dialog(ctx: &Context, state: &mut ProfilesState) {
    let Some(dialog) = &mut state.delete else {
        return;
    };
    let Some(index) = state.profiles.iter().position(|p| p.id == dialog.id) else {
        state.delete = None;
        return;
    };
    let p = palette(ctx);
    let name = state.profiles[index].name.clone();
    let confirm_label = format!("Delete “{name}”");
    let mut confirmed = false;
    let mut cancelled = false;
    let response = egui::Modal::new(Id::new("profiles-delete")).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.label(
            RichText::new("Delete this profile?")
                .font(semibold(size::SUBTITLE))
                .color(color(p.text)),
        );
        ui.add_space(space::XS);
        ui.label(
            RichText::new(format!(
                "“{name}” will be removed from your saved profiles. The keyboard keeps its current lighting."
            ))
            .size(size::BODY)
            .color(color(p.text_muted)),
        );
        ui.add_space(space::LG);
        ui.horizontal(|ui| {
            let spacing = space::SM;
            let cancel_width = button_width(ui, "Cancel");
            let delete_width = button_width(ui, &confirm_label);
            ui.spacing_mut().item_spacing.x = spacing;
            ui.add_space((ui.available_width() - cancel_width - delete_width - spacing).max(0.0));
            let cancel = ui.button("Cancel");
            if dialog.fresh {
                // The safe choice has focus when the dialog opens.
                cancel.request_focus();
                dialog.fresh = false;
            }
            cancelled |= cancel.clicked();
            let delete = ui.add(Button::new(
                RichText::new(&confirm_label).color(color(p.error)),
            ));
            confirmed |= delete.clicked();
        });
    });
    let opener = dialog.opener;
    if confirmed {
        let id = state.profiles.remove(index).id;
        let next = state.profiles[index.min(state.profiles.len() - 1)].id;
        state.delete = None;
        state.rename = state.rename.take().filter(|r| r.id != id);
        state.select(next);
        state.focus_row = Some(next);
        state.scroll_to = Some(next);
        let now = ctx.input(|input| input.time);
        state.notify(format!("Deleted “{name}”."), None, now);
        ctx.request_repaint();
    } else if cancelled || response.should_close() {
        state.delete = None;
        ctx.memory_mut(|memory| memory.request_focus(opener));
        ctx.request_repaint();
    }
}
