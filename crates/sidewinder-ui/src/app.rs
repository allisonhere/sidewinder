// SPDX-License-Identifier: GPL-2.0-or-later
//! The application shell: navigation, top bar, action bar and appearance
//! settings around the current screen.

use std::time::Duration;

use egui::{
    Align, Button, Context, Frame, KeyboardShortcut, Layout, Margin, Modifiers, PopupCloseBehavior,
    RichText, Ui,
};
use sidewinder_core::{DeviceDef, Rgb, Transport};
use sidewinder_ipc::{OverridesWire, SettingsWire, StatusWire};

use crate::model::{Document, Settings};
use crate::screens::profiles::{Command, ProfilesState};
use crate::screens::{device, lightbar, lighting, matrix, profiles};
use crate::service::{Connection, Event, STATUS_EVERY, Service};
use crate::state::{Remembered, Storage};
use crate::theme::tokens::{size, space};
use crate::theme::{
    self, AccentChoice, Appearance, ManualMode, Palette, ThemeInput, ThemeSource, color, omarchy,
    semibold,
};
use crate::updates::Updates;
use crate::widgets::{ChipTone, chip, nav_item, primary_button, settings_button, shortcut_hint};

const NAV_WIDTH: f32 = 208.0;
const NAV_COMPACT_WIDTH: f32 = 148.0;
/// Window width below which the navigation rail uses its compact width.
const NAV_COMPACT_BELOW: f32 = 860.0;
const APPLY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, egui::Key::Enter);
/// The vertical band of the logo icon that holds the artwork, as fractions of
/// its height; the rest is transparent padding.
const LOGO_BAND: (f32, f32) = (0.155, 0.845);
const LOGO_PNG: &[u8] = include_bytes!("../../../packaging/icons/512x512/sidewinder.png");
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
/// How long a change waits before it is written, so a drag writes once.
const SAVE_DELAY: Duration = Duration::from_millis(400);
/// How often the Omarchy theme is looked at for a switch.
const THEME_CHECK: Duration = Duration::from_millis(1500);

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
    logo: egui::TextureHandle,
    service: Service,
    connection: Connection,
    /// What was sent and not yet answered.
    in_flight: Option<Document>,
    /// Why the last apply failed.
    apply_error: Option<String>,
    status_pending: bool,
    next_status: f64,
    /// Whether the keyboard's current settings have been read once.
    adopted: bool,
    storage: Storage,
    /// What was last read from or written to the state file.
    saved: Option<Remembered>,
    updates: Updates,
    /// When the state first differed from `saved`, for the save delay.
    dirty_since: Option<f64>,
    /// The Omarchy theme directory being watched.
    theme_dir: Option<std::path::PathBuf>,
    theme_stamp: Option<String>,
    next_theme_check: f64,
}

/// Upload the embedded logo as a texture.
fn load_logo(ctx: &Context) -> egui::TextureHandle {
    let icon = eframe::icon_data::from_png_bytes(LOGO_PNG).expect("the embedded logo is a PNG");
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    ctx.load_texture("sidewinder-logo", image, egui::TextureOptions::LINEAR)
}

impl App {
    /// Create the app, connected to the daemon at the usual socket, and set up
    /// fonts and theme.
    #[must_use]
    pub fn new(ctx: &Context) -> Self {
        let mut app = Self::with_socket(ctx, sidewinder_ipc::socket_path());
        // The keyboard that is plugged in. Tests keep the first definition so
        // they do not depend on the machine they run on.
        app.device =
            sidewinder_devices::detect(std::path::Path::new(sidewinder_devices::SYSFS_USB));
        app.restore(ctx, Storage::default_location());
        app
    }

    /// Create the app, connected to the daemon at `socket`.
    #[must_use]
    pub fn with_socket(ctx: &Context, socket: std::path::PathBuf) -> Self {
        theme::install_fonts(ctx);
        let device = sidewinder_devices::builtin()
            .first()
            .expect("at least one built-in device");
        let omarchy = omarchy::load_current();
        let appearance = Appearance::default();
        let palette = Palette::generate(appearance.resolve(omarchy));
        theme::apply(ctx, &palette);
        let logo = load_logo(ctx);
        Self {
            logo,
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
            service: Service::start(ctx, socket),
            connection: Connection::Connecting,
            in_flight: None,
            apply_error: None,
            status_pending: false,
            next_status: 0.0,
            adopted: false,
            storage: Storage::none(),
            saved: None,
            updates: Updates::off(),
            dirty_since: None,
            theme_stamp: omarchy::current_theme_dir().and_then(|d| omarchy::generation_of(&d)),
            theme_dir: omarchy::current_theme_dir(),
            next_theme_check: 0.0,
        }
    }

    /// Start with explicit appearance settings and no Omarchy lookup, so tests
    /// do not depend on the machine they run on.
    #[must_use]
    pub fn with_appearance(
        ctx: &Context,
        appearance: Appearance,
        omarchy: Option<ThemeInput>,
        socket: std::path::PathBuf,
    ) -> Self {
        let mut app = Self::with_socket(ctx, socket);
        app.appearance = appearance;
        app.omarchy = omarchy;
        app.omarchy_name = omarchy.map(|_| "Test theme".to_owned());
        // Tests must not read the theme of the machine they run on.
        app.theme_dir = None;
        app.theme_stamp = None;
        // Tests drive frames by hand; a still preview lets the UI settle.
        crate::preview::set_animation(ctx, false);
        app.refresh_theme(ctx);
        app
    }

    /// Remember the look and the draft in `storage` from now on, and start from
    /// what it holds. A first run, or a file that cannot be read, keeps the
    /// defaults.
    pub fn restore(&mut self, ctx: &Context, storage: Storage) {
        if let Some(state) = storage.load() {
            self.appearance = state.appearance;
            self.custom_accent = state.custom_accent;
            crate::preview::set_animation(ctx, state.animate);
            self.draft = state.draft;
            self.updates.automatic = state.check_updates;
            self.refresh_theme(ctx);
        }
        self.storage = storage;
        self.saved = Some(self.remembered(ctx));
        self.dirty_since = None;
    }

    /// Follow the Omarchy theme in `dir` (a `current/theme` directory), starting
    /// with what it holds now. For tests; the app follows the real one.
    pub fn follow_theme_in(&mut self, ctx: &Context, dir: std::path::PathBuf) {
        self.omarchy = omarchy::load_from(&dir);
        self.omarchy_name = omarchy::name_from(&dir);
        self.theme_stamp = omarchy::generation_of(&dir);
        self.theme_dir = Some(dir);
        self.refresh_theme(ctx);
    }

    /// The state the window remembers.
    fn remembered(&self, ctx: &Context) -> Remembered {
        Remembered {
            appearance: self.appearance,
            custom_accent: self.custom_accent,
            animate: crate::preview::animation_enabled(ctx),
            draft: self.draft.clone(),
            check_updates: self.updates.automatic,
        }
    }

    /// Write the remembered state shortly after it changes, once, not on every
    /// edit of a drag.
    fn remember(&mut self, ctx: &Context, now: f64) {
        let current = self.remembered(ctx);
        if self.saved.as_ref() == Some(&current) {
            self.dirty_since = None;
            return;
        }
        let since = *self.dirty_since.get_or_insert(now);
        let wait = SAVE_DELAY.as_secs_f64() - (now - since);
        if wait > 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
        } else {
            self.storage.save(&current);
            self.saved = Some(current);
            self.dirty_since = None;
        }
    }

    /// Notice an Omarchy theme switch within a couple of seconds, focused or not.
    fn watch_theme(&mut self, ctx: &Context, now: f64) {
        let Some(dir) = self.theme_dir.clone() else {
            return;
        };
        if now >= self.next_theme_check {
            self.next_theme_check = now + THEME_CHECK.as_secs_f64();
            let stamp = omarchy::generation_of(&dir);
            if stamp != self.theme_stamp {
                self.theme_stamp = stamp;
                self.omarchy = omarchy::load_from(&dir);
                self.omarchy_name = omarchy::name_from(&dir);
            }
        }
        ctx.request_repaint_after(Duration::from_secs_f64(
            (self.next_theme_check - now).max(0.05),
        ));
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

    /// Whether any request to the daemon (status, apply, profiles) is waiting
    /// for its answer.
    #[must_use]
    pub fn busy(&self) -> bool {
        !self.service.idle()
    }

    /// What the app knows about the daemon.
    #[must_use]
    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    /// Why the last apply failed, if it did.
    #[must_use]
    pub fn apply_error(&self) -> Option<&str> {
        self.apply_error.as_deref()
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

    /// Send the draft to the keyboard. The answer arrives later; until then the
    /// draft stays "not applied".
    fn apply_lighting(&mut self) {
        if self.in_flight.is_some() {
            return;
        }
        self.service.apply(
            SettingsWire::from_settings(&self.draft.lighting),
            OverridesWire::from_overrides(&self.draft.overrides()),
        );
        self.in_flight = Some(self.draft.clone());
        self.apply_error = None;
    }

    /// Send a saved profile to the keyboard, so the daemon marks it active.
    /// The draft already holds the profile's document.
    fn apply_profile(&mut self, id: String) {
        if self.in_flight.is_some() {
            return;
        }
        self.service.apply_profile(id);
        self.in_flight = Some(self.draft.clone());
        self.apply_error = None;
    }

    /// Ask for the daemon's status now, instead of at the next tick.
    fn refresh_status(&mut self) {
        self.service.status();
        self.status_pending = true;
    }

    /// An apply went through: what was sent is now on the keyboard, and the
    /// daemon's idea of the active profile may have changed.
    fn applied_ok(&mut self, now: f64) {
        if let Some(sent) = self.in_flight.take() {
            self.applied = sent;
            self.applied_at = Some(now);
        }
        self.apply_error = None;
        self.refresh_status();
    }

    /// A request failed. If the daemon could not be reached at all, say so.
    fn failed(&mut self, why: &str) {
        if why.starts_with("Can't reach") {
            self.connection = Connection::Offline(why.to_owned());
            self.profiles.clear();
        }
    }

    /// Take in what the daemon answered and ask for its status now and then.
    fn poll_service(&mut self, ctx: &Context) {
        let now = ctx.input(|input| input.time);
        for event in self.service.poll() {
            match event {
                Event::Status(Ok(status)) => {
                    self.status_pending = false;
                    self.adopt(&status);
                    self.profiles.set_active(status.active_profile.clone());
                    if self.profiles.is_empty() {
                        self.service.profiles();
                    }
                    self.connection = Connection::Online(Box::new(status));
                }
                Event::Status(Err(why)) => {
                    self.status_pending = false;
                    self.connection = Connection::Offline(why);
                    self.profiles.clear();
                }
                Event::Applied(Ok(_)) => self.applied_ok(now),
                Event::ProfileApplied(Ok(_)) => {
                    self.applied_ok(now);
                    self.service.profiles();
                }
                Event::Applied(Err(why)) | Event::ProfileApplied(Err(why)) => {
                    self.in_flight = None;
                    self.failed(&why);
                    self.apply_error = Some(why);
                }
                Event::Profiles(Ok((profiles, active))) => self.profiles.load(&profiles, active),
                Event::Profiles(Err(why)) => {
                    self.failed(&why);
                    self.profiles.load_failed(why);
                }
                Event::ProfileSaved(result) | Event::ProfileDeleted(result) => {
                    if let Err(why) = &result {
                        self.failed(why);
                    }
                    self.profiles.changed(result, now);
                }
            }
        }
        if !self.status_pending && now >= self.next_status {
            self.service.status();
            self.status_pending = true;
            self.next_status = now + STATUS_EVERY.as_secs_f64();
        }
        ctx.request_repaint_after(STATUS_EVERY);
    }

    /// The first time the daemon reports what the keyboard shows, take it as
    /// what is applied. With nothing edited, the draft starts from it too. A
    /// restored draft that already matches it counts as applied; one that
    /// differs stays a pending change.
    fn adopt(&mut self, status: &StatusWire) {
        if std::mem::replace(&mut self.adopted, true) || self.in_flight.is_some() {
            return;
        }
        let Some(settings) = status
            .last_applied
            .as_ref()
            .and_then(|wire| wire.into_settings().ok())
        else {
            return;
        };
        if !self.pending() {
            self.draft.lighting = settings.clone();
            self.applied.lighting = settings;
        } else if self.draft.lighting == settings {
            self.applied = self.draft.clone();
        } else {
            self.applied.lighting = settings;
        }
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
            // Keeps the logo where it sat above the gear's old row.
            ui.allocate_space(egui::vec2(0.0, 36.0));
            ui.add_space(space::SM);
            // The icon is the wide logo centered in a square; show only the
            // band it occupies, across the whole rail.
            let width = ui.available_width();
            ui.add(
                egui::Image::new(&self.logo)
                    .uv(egui::Rect::from_min_max(
                        egui::pos2(0.0, LOGO_BAND.0),
                        egui::pos2(1.0, LOGO_BAND.1),
                    ))
                    .fit_to_exact_size(egui::vec2(width, width * (LOGO_BAND.1 - LOGO_BAND.0)))
                    .maintain_aspect_ratio(false)
                    .alt_text("Sidewinder logo"),
            );
        });
    }

    fn appearance_menu(&mut self, row: &egui::Response) {
        egui::Popup::menu(row)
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
                ui.add_space(space::MD);
                ui.label(
                    RichText::new("Updates")
                        .font(semibold(size::BODY))
                        .color(color(p.text)),
                );
                ui.label(
                    RichText::new(format!(
                        "Version {}. {}",
                        crate::updates::current_version(),
                        self.updates.status.summary()
                    ))
                    .size(size::CAPTION)
                    .color(color(p.text_muted)),
                );
                ui.checkbox(&mut self.updates.automatic, "Check once a day")
                    .on_hover_text("Contacts github.com. Nothing is sent to the keyboard.");
                let now = ui.input(|input| input.time);
                if ui
                    .add_enabled(!self.updates.busy(), egui::Button::new("Check now"))
                    .clicked()
                {
                    self.updates.check_now(now);
                }
            });
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let transport = self.device.usb.first().map_or("", |id| match id.transport {
            Transport::Wired => "Wired",
            Transport::Wireless => "Wireless",
        });
        let mut gear = None;
        let mut open_updates = false;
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
                // Right to left: the gear is the rightmost, the status beside it.
                gear = Some(settings_button(ui, "Appearance"));
                if let Some(release) = self.updates.news() {
                    let label = format!("Update {}", release.version);
                    let chip = chip(ui, &label, ChipTone::Notice);
                    let click = ui.interact(chip.rect, chip.id.with("open"), egui::Sense::click());
                    open_updates |= click
                        .on_hover_text("A new version is ready. Open the Device screen.")
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked();
                }
                match &self.connection {
                    Connection::Connecting => {}
                    Connection::Offline(why) => {
                        chip(ui, "Service not running", ChipTone::Notice).on_hover_text(format!(
                            "Nothing can reach the keyboard until sidewinderd runs.\nStart it with: systemctl --user start sidewinderd\n({why})"
                        ));
                    }
                    Connection::Online(_) if self.connection.keyboard_found() => {
                        chip(ui, "Connected", ChipTone::Neutral);
                    }
                    Connection::Online(_) => {
                        chip(ui, "Keyboard not found", ChipTone::Notice).on_hover_text(
                            "sidewinderd is running, but the keyboard is not on the USB bus.",
                        );
                    }
                }
            },
        );
        if open_updates {
            self.screen = Screen::Device;
        }
        if let Some(gear) = gear {
            self.appearance_menu(&gear);
        }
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
        let applying = self.in_flight.is_some();
        let (text, ink) = if applying {
            ("Applying\u{2026}".to_owned(), p.text_muted)
        } else if let Some(why) = &self.apply_error {
            (format!("Not applied: {why}"), p.error)
        } else if self.pending() {
            ("Changes not applied yet".to_owned(), p.warning)
        } else if flashing {
            ("Applied to the keyboard".to_owned(), p.success)
        } else {
            ("Matches the last applied settings".to_owned(), p.text_muted)
        };
        egui::Sides::new().shrink_left().truncate().show(
            ui,
            |ui| {
                ui.label(RichText::new(&text).size(size::BODY).color(color(ink)))
                    .on_hover_text(&text);
            },
            |ui| {
                let hint = format!(
                    "{}  ({})",
                    self.draft.lighting.effect.effect().name(),
                    shortcut_hint(ui.ctx(), &APPLY)
                );
                let apply = ui
                    .add_enabled_ui(!applying, |ui| primary_button(ui, "Apply to keyboard"))
                    .inner;
                if apply.on_hover_text(hint).clicked() {
                    self.apply_lighting();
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
            // Look now rather than at the next check.
            self.next_theme_check = 0.0;
        }
        self.was_focused = focused;
        let now = ctx.input(|input| input.time);
        self.watch_theme(&ctx, now);
        self.refresh_theme(&ctx);
        self.poll_service(&ctx);
        self.updates.poll(now);
        self.remember(&ctx, now);

        if ctx.input_mut(|input| input.consume_shortcut(&APPLY)) {
            self.apply_lighting();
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
                        &self.connection,
                    ),
                    Screen::Device => {
                        device::show(ui, self.device, &self.connection, &mut self.updates)
                    }
                };
                self.overflows = outcome.overflows;
                if outcome.apply {
                    self.apply_lighting();
                }
            });
        for command in self.profiles.take_commands() {
            match command {
                Command::Save(profile) => {
                    self.service.save_profile(profile);
                    self.service.profiles();
                }
                Command::Delete(id) => {
                    self.service.delete_profile(id);
                    self.service.profiles();
                }
                Command::Use(id) => self.apply_profile(id),
            }
        }
    }
}

fn theme_accent_picker(ui: &mut Ui, value: &mut Rgb) {
    crate::widgets::colour_field(ui, "accent", value, &ACCENT_PRESETS);
}
