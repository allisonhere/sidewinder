// SPDX-License-Identifier: GPL-2.0-or-later
//! The application shell: navigation, top bar, action bar and appearance
//! settings around the current screen.

use std::time::Duration;

use egui::{
    Align, Button, Context, Frame, KeyboardShortcut, Layout, Margin, Modifiers, PopupCloseBehavior,
    RichText, Ui,
};
use sidewinder_core::{DeviceDef, Rgb, Transport};

use crate::model::{Document, Settings};
use crate::screens::profiles::ProfilesState;
use crate::screens::{device, lightbar, lighting, matrix, profiles};
use crate::theme::tokens::{size, space};
use crate::theme::{
    self, AccentChoice, Appearance, ManualMode, Palette, ThemeInput, ThemeSource, color, omarchy,
    semibold,
};
use crate::widgets::{ChipTone, chip, nav_item, primary_button, shortcut_hint};

const NAV_WIDTH: f32 = 208.0;
const NAV_COMPACT_WIDTH: f32 = 148.0;
/// Window width below which the navigation rail uses its compact width.
const NAV_COMPACT_BELOW: f32 = 860.0;
const APPLY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, egui::Key::Enter);
const ACCENT_PRESETS: [Rgb; 6] = [
    Rgb::new(0x00, 0xaa, 0xff),
    Rgb::new(0x00, 0xd5, 0xff),
    Rgb::new(0x44, 0xff, 0x88),
    Rgb::new(0xff, 0x37, 0x5f),
    Rgb::new(0xff, 0xd1, 0x66),
    Rgb::new(0xa7, 0x8b, 0xfa),
];
/// How long "Applied" stays in the status line.
const APPLIED_FLASH: Duration = Duration::from_secs(4);

/// A screen of the app, in navigation order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Effect, colours and brightness.
    Lighting,
    /// Per-key colours.
    Matrix,
    /// Underglow colours.
    Lightbar,
    /// Saved profiles.
    Profiles,
    /// Connection and safety facts.
    Device,
}

impl Screen {
    const ALL: [Self; 5] = [
        Self::Lighting,
        Self::Matrix,
        Self::Lightbar,
        Self::Profiles,
        Self::Device,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Lighting => "Lighting",
            Self::Matrix => "Keyboard matrix",
            Self::Lightbar => "Lightbar",
            Self::Profiles => "Profiles",
            Self::Device => "Device",
        }
    }
}

/// The theme choice as one radio group: the two sources and two manual modes
/// collapse to three options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThemeChoice {
    Omarchy,
    Dark,
    Light,
}

/// The application.
pub struct App {
    device: &'static DeviceDef,
    screen: Screen,
    appearance: Appearance,
    custom_accent: Rgb,
    omarchy: Option<ThemeInput>,
    omarchy_name: Option<String>,
    palette: Palette,
    was_focused: bool,
    draft: Document,
    applied: Document,
    profiles: ProfilesState,
    applied_at: Option<f64>,
    overflows: bool,
}

impl App {
    /// Create the app and set up fonts and theme.
    #[must_use]
    pub fn new(ctx: &Context) -> Self {
        theme::install_fonts(ctx);
        let device = sidewinder_devices::builtin()
            .first()
            .expect("at least one built-in device");
        let omarchy = omarchy::load_current();
        let appearance = Appearance::default();
        let palette = Palette::generate(appearance.resolve(omarchy));
        theme::apply(ctx, &palette);
        Self {
            device,
            screen: Screen::Lighting,
            appearance,
            custom_accent: ACCENT_PRESETS[1],
            omarchy,
            omarchy_name: omarchy::current_theme_name(),
            palette,
            was_focused: true,
            draft: Document::default(),
            applied: Document::default(),
            profiles: ProfilesState::default(),
            applied_at: None,
            overflows: false,
        }
    }

    /// Start with explicit appearance settings and no Omarchy lookup, so tests
    /// do not depend on the machine they run on.
    #[must_use]
    pub fn with_appearance(
        ctx: &Context,
        appearance: Appearance,
        omarchy: Option<ThemeInput>,
    ) -> Self {
        let mut app = Self::new(ctx);
        app.appearance = appearance;
        app.omarchy = omarchy;
        app.omarchy_name = omarchy.map(|_| "Test theme".to_owned());
        // Tests drive frames by hand; a still preview lets the UI settle.
        crate::preview::set_animation(ctx, false);
        app.refresh_theme(ctx);
        app
    }

    /// The lighting settings being edited.
    #[must_use]
    pub fn draft(&self) -> &Settings {
        &self.draft.lighting
    }

    /// The whole draft: lighting, matrix and lightbar.
    #[must_use]
    pub fn document(&self) -> &Document {
        &self.draft
    }

    /// Mutable access to the whole draft, for tests.
    pub fn document_mut(&mut self) -> &mut Document {
        &mut self.draft
    }

    /// Switch to a screen.
    pub fn open(&mut self, screen: Screen) {
        self.screen = screen;
    }

    /// Mutable access, for tests that set up a state.
    pub fn draft_mut(&mut self) -> &mut Settings {
        &mut self.draft.lighting
    }

    /// Whether the current screen is taller than the window and scrolls.
    #[must_use]
    pub fn overflows(&self) -> bool {
        self.overflows
    }

    /// The palette in use.
    #[must_use]
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// The settings last applied.
    #[must_use]
    pub fn applied(&self) -> &Settings {
        &self.applied.lighting
    }

    /// Regenerate and apply the palette if the inputs changed.
    fn refresh_theme(&mut self, ctx: &Context) {
        let palette = Palette::generate(self.appearance.resolve(self.omarchy));
        if palette != self.palette {
            self.palette = palette;
            theme::apply(ctx, &self.palette);
        }
    }

    fn apply_lighting(&mut self, ctx: &Context) {
        self.applied = self.draft.clone();
        self.applied_at = Some(ctx.input(|input| input.time));
    }

    fn pending(&self) -> bool {
        self.draft != self.applied
    }

    fn theme_choice(&self) -> ThemeChoice {
        match (self.appearance.source, self.appearance.manual_mode) {
            (ThemeSource::Omarchy, _) => ThemeChoice::Omarchy,
            (ThemeSource::Manual, ManualMode::Dark) => ThemeChoice::Dark,
            (ThemeSource::Manual, ManualMode::Light) => ThemeChoice::Light,
        }
    }

    fn nav(&mut self, ui: &mut Ui) {
        let p = self.palette;
        ui.add_space(space::SM);
        ui.horizontal(|ui| {
            ui.add_space(space::SM);
            ui.label(
                RichText::new("Sidewinder")
                    .font(semibold(size::SUBTITLE))
                    .color(color(p.text)),
            );
        });
        ui.add_space(space::LG);
        for screen in Screen::ALL {
            if nav_item(ui, screen.label(), self.screen == screen).clicked() {
                self.screen = screen;
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(space::SM);
            self.appearance_menu(ui);
        });
    }

    fn appearance_menu(&mut self, ui: &mut Ui) {
        let row = nav_item(ui, "Appearance", false);
        egui::Popup::menu(&row)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_min_width(260.0);
                let p = self.palette;
                ui.label(
                    RichText::new("Theme")
                        .font(semibold(size::BODY))
                        .color(color(p.text)),
                );
                let mut choice = self.theme_choice();
                let omarchy_label = match &self.omarchy_name {
                    Some(name) => format!("Follow Omarchy ({name})"),
                    None => "Follow Omarchy".to_owned(),
                };
                ui.radio_value(&mut choice, ThemeChoice::Omarchy, omarchy_label);
                ui.radio_value(&mut choice, ThemeChoice::Dark, "Dark");
                ui.radio_value(&mut choice, ThemeChoice::Light, "Light");
                match choice {
                    ThemeChoice::Omarchy => self.appearance.source = ThemeSource::Omarchy,
                    ThemeChoice::Dark => {
                        (self.appearance.source, self.appearance.manual_mode) =
                            (ThemeSource::Manual, ManualMode::Dark)
                    }
                    ThemeChoice::Light => {
                        (self.appearance.source, self.appearance.manual_mode) =
                            (ThemeSource::Manual, ManualMode::Light)
                    }
                }
                if choice == ThemeChoice::Omarchy && self.omarchy.is_none() {
                    ui.label(
                        RichText::new("No Omarchy theme found; using the built-in dark theme.")
                            .size(size::CAPTION)
                            .color(color(p.text_muted)),
                    );
                }
                ui.add_space(space::MD);
                ui.label(
                    RichText::new("Accent")
                        .font(semibold(size::BODY))
                        .color(color(p.text)),
                );
                let mut custom = matches!(self.appearance.accent, AccentChoice::Custom(_));
                ui.radio_value(&mut custom, false, "Theme accent");
                ui.radio_value(&mut custom, true, "Custom");
                if custom {
                    theme_accent_picker(ui, &mut self.custom_accent);
                    self.appearance.accent = AccentChoice::Custom(self.custom_accent);
                } else {
                    self.appearance.accent = AccentChoice::Theme;
                }
                ui.add_space(space::MD);
                ui.label(
                    RichText::new("Motion")
                        .font(semibold(size::BODY))
                        .color(color(p.text)),
                );
                let mut animate = crate::preview::animation_enabled(ui.ctx());
                if ui
                    .checkbox(&mut animate, "Animate previews")
                    .on_hover_text("Off shows one still frame and keeps the window idle.")
                    .changed()
                {
                    crate::preview::set_animation(ui.ctx(), animate);
                }
            });
    }

    fn top_bar(&self, ui: &mut Ui) {
        let p = self.palette;
        let transport = self.device.usb.first().map_or("", |id| match id.transport {
            Transport::Wired => "Wired",
            Transport::Wireless => "Wireless",
        });
        egui::Sides::new().shrink_left().truncate().show(
            ui,
            |ui| {
                ui.label(
                    RichText::new(&self.device.name)
                        .font(semibold(size::SUBTITLE))
                        .color(color(p.text)),
                );
                // Facts are dropped before the name gets cut off.
                if ui.available_width() > 90.0 {
                    chip(ui, transport, ChipTone::Neutral);
                }
            },
            |ui| {
                chip(ui, "Design preview", ChipTone::Notice)
                    .on_hover_text("Nothing you do here is sent to the keyboard yet.");
            },
        );
    }

    fn action_bar(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let now = ui.input(|input| input.time);
        let flashing = self
            .applied_at
            .is_some_and(|at| now - at < APPLIED_FLASH.as_secs_f64());
        if flashing {
            ui.ctx().request_repaint_after(APPLIED_FLASH);
        }
        let (text, ink) = if self.pending() {
            ("Changes not applied yet", p.warning)
        } else if flashing {
            ("Applied (design preview: nothing was sent)", p.success)
        } else {
            ("Matches the last applied settings", p.text_muted)
        };
        egui::Sides::new().shrink_left().truncate().show(
            ui,
            |ui| {
                ui.label(RichText::new(text).size(size::BODY).color(color(ink)));
            },
            |ui| {
                let hint = format!(
                    "{}  ({})",
                    self.draft.lighting.effect.effect().name(),
                    shortcut_hint(ui.ctx(), &APPLY)
                );
                if primary_button(ui, "Apply to keyboard")
                    .on_hover_text(hint)
                    .clicked()
                {
                    self.apply_lighting(ui.ctx());
                }
                let revert = ui.add_enabled(self.pending(), Button::new("Revert"));
                if revert.on_disabled_hover_text("Nothing to revert").clicked() {
                    self.draft = self.applied.clone();
                }
            },
        );
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Pick up an Omarchy theme switch the moment the window regains focus.
        let focused = ctx.input(|input| input.viewport().focused.unwrap_or(true));
        if focused && !self.was_focused {
            self.omarchy = omarchy::load_current();
            self.omarchy_name = omarchy::current_theme_name();
        }
        self.was_focused = focused;
        self.refresh_theme(&ctx);

        if ctx.input_mut(|input| input.consume_shortcut(&APPLY)) {
            self.apply_lighting(&ctx);
        }

        let p = self.palette;
        let bar_frame = |vertical: i8| {
            Frame::new()
                .fill(color(p.surface))
                .inner_margin(Margin::symmetric(space::LG as i8, vertical))
        };
        // A tiling window manager may hand the app less than its minimum, so
        // the rail narrows before the content does.
        let nav_width = if ui.available_width() >= NAV_COMPACT_BELOW {
            NAV_WIDTH
        } else {
            NAV_COMPACT_WIDTH
        };
        egui::Panel::left("nav")
            .exact_size(nav_width)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(color(p.surface))
                    .inner_margin(Margin::same(space::SM as i8)),
            )
            .show(ui, |ui| self.nav(ui));
        egui::Panel::top("top")
            .frame(bar_frame(space::SM as i8))
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("actions")
            .frame(bar_frame(space::SM as i8 + 2))
            .show(ui, |ui| self.action_bar(ui));
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(color(p.bg))
                    .inner_margin(Margin::symmetric(space::LG as i8, 0)),
            )
            .show(ui, |ui| {
                let outcome = match self.screen {
                    Screen::Lighting => lighting::show(ui, self.device, &mut self.draft),
                    Screen::Matrix => matrix::show(ui, self.device, &mut self.draft),
                    Screen::Lightbar => lightbar::show(ui, self.device, &mut self.draft),
                    Screen::Profiles => profiles::show(
                        ui,
                        &mut self.profiles,
                        &mut self.draft,
                        &self.applied,
                        self.device,
                    ),
                    Screen::Device => device::show(ui, self.device),
                };
                self.overflows = outcome.overflows;
                if outcome.apply {
                    self.apply_lighting(ui.ctx());
                }
            });
    }
}

fn theme_accent_picker(ui: &mut Ui, value: &mut Rgb) {
    crate::widgets::colour_field(ui, "accent", value, &ACCENT_PRESETS);
}
