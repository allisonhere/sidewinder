// SPDX-License-Identifier: GPL-2.0-or-later
//! Helpers shared by the integration tests: a ready-made app harness, two
//! real Omarchy themes and the screen sizes the app must fit without scrolling.
#![allow(dead_code, missing_docs)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use egui::Vec2;
use egui_kittest::Harness;
use sidewinder_backend::RecordingBackend;
use sidewinder_core::Rgb;
use sidewinder_engine::{EffectId, Settings, Value};
use sidewinder_ui::App;
use sidewinder_ui::theme::{AccentChoice, Appearance, ThemeInput, ThemeSource};

/// Common desktop sizes the screens must fit at without a scrollbar.
pub const FIT_SIZES: [(f32, f32); 7] = [
    (1264.0, 691.0),
    (1280.0, 720.0),
    (1366.0, 768.0),
    (1280.0, 800.0),
    (1440.0, 900.0),
    (1280.0, 1024.0),
    (1920.0, 1080.0),
];

/// The Omarchy "Azure Glow" theme (dark).
pub fn azure_glow() -> ThemeInput {
    ThemeInput {
        background: "#0a0f1a".parse().unwrap(),
        foreground: "#a8dfff".parse().unwrap(),
        accent: "#00aaff".parse().unwrap(),
        dark: true,
    }
}

/// The Catppuccin Latte theme (light).
pub fn latte() -> ThemeInput {
    ThemeInput {
        background: "#eff1f5".parse().unwrap(),
        foreground: "#4c4f69".parse().unwrap(),
        accent: "#1e66f5".parse().unwrap(),
        dark: false,
    }
}

/// A real daemon on a temporary socket with a recording backend: nothing
/// reaches hardware, and the test can read every command it was sent.
pub struct TestDaemon {
    /// The socket the daemon listens on.
    pub socket: PathBuf,
    /// Every command the daemon sent to its backend.
    pub backend: RecordingBackend,
    shutdown: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    _dir: tempfile::TempDir,
}

impl TestDaemon {
    /// Start a daemon with the built-in profiles and a connected keyboard.
    pub fn start() -> Self {
        Self::start_with(sidewinderd::Persistence::Memory)
    }

    /// Start a daemon with the built-in profiles that keeps profile changes
    /// in `persistence`. `Persistence::Locked(..)` refuses every change.
    pub fn start_with(persistence: sidewinderd::Persistence) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("sidewinder.sock");
        let backend = RecordingBackend::new();
        let daemon = Arc::new(sidewinderd::Daemon::new(
            &sidewinder_devices::builtin()[0],
            Box::new(backend.clone()),
            sidewinder_profiles::Collection::seeded(),
            persistence,
            sidewinderd::Options::default(),
        ));
        let listener = sidewinderd::bind(&socket).unwrap();
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&shutdown);
        let thread = std::thread::spawn(move || {
            sidewinderd::serve(&daemon, &listener, &flag).unwrap();
            daemon.shutdown();
        });
        Self {
            socket,
            backend,
            shutdown,
            thread: Some(thread),
            _dir: dir,
        }
    }
}

impl Drop for TestDaemon {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

/// Step frames until the app has no request waiting for the daemon. Every
/// frame is a quarter second of simulated time, and the daemon takes up to
/// 25 ms to notice a connection, so the wait between frames is long enough to
/// keep timers (the status poll, the "Applied" flash) from running out.
pub fn settle(harness: &mut Harness<'_, App>) {
    let start = Instant::now();
    loop {
        harness.run();
        if !harness.state().busy() {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "the daemon never answered"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// A socket nothing listens on: the app starts with no daemon.
pub fn no_daemon() -> PathBuf {
    PathBuf::from("/nonexistent/sidewinder.sock")
}

/// An app in a window of `size`, following `theme` through the Omarchy source,
/// with no daemon running.
pub fn harness_with(size: Vec2, theme: ThemeInput, accent: AccentChoice) -> Harness<'static, App> {
    harness_at(size, theme, accent, no_daemon())
}

/// The default test app connected to `daemon`, with the answer to its first
/// status request already in.
pub fn harness_online(daemon: &TestDaemon) -> Harness<'static, App> {
    harness_online_sized(daemon, Vec2::new(1180.0, 760.0))
}

/// Like [`harness_online`], in a window of `size`.
pub fn harness_online_sized(daemon: &TestDaemon, size: Vec2) -> Harness<'static, App> {
    harness_online_themed(daemon, size, ThemeInput::FALLBACK_DARK, AccentChoice::Theme)
}

/// Like [`harness_online`], in a window of `size` following `theme`.
pub fn harness_online_themed(
    daemon: &TestDaemon,
    size: Vec2,
    theme: ThemeInput,
    accent: AccentChoice,
) -> Harness<'static, App> {
    harness_at(size, theme, accent, daemon.socket.clone())
}

fn harness_at(
    size: Vec2,
    theme: ThemeInput,
    accent: AccentChoice,
    socket: PathBuf,
) -> Harness<'static, App> {
    let appearance = Appearance {
        source: ThemeSource::Omarchy,
        accent,
        ..Appearance::default()
    };
    let mut harness = Harness::builder()
        .with_size(size)
        .with_theme(if theme.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        })
        .build_eframe(move |cc| {
            App::with_appearance(&cc.egui_ctx, appearance, Some(theme), socket)
        });
    settle(&mut harness);
    harness
}

/// The default test app: dark, 1180x760.
pub fn harness() -> Harness<'static, App> {
    harness_with(
        Vec2::new(1180.0, 760.0),
        ThemeInput::FALLBACK_DARK,
        AccentChoice::Theme,
    )
}

/// Write the current frame to `$SIDEWINDER_REVIEW_DIR/<name>.png` (default
/// `/tmp/sidewinder-review`) for design review. Needs a graphics adapter.
pub fn save_png(harness: &mut Harness<'_, App>, name: &str) {
    let dir =
        std::env::var("SIDEWINDER_REVIEW_DIR").unwrap_or_else(|_| "/tmp/sidewinder-review".into());
    std::fs::create_dir_all(&dir).unwrap();
    let path = format!("{dir}/{name}.png");
    harness
        .render()
        .expect("needs a graphics adapter")
        .save(&path)
        .unwrap();
    println!("{path}");
}

/// The shared `colour` parameter (the colour of Static, the base of Custom keys).
pub fn primary(settings: &Settings) -> Rgb {
    let spec = EffectId::STATIC.effect().params()[0];
    match settings.params.value(&spec) {
        Value::Colour(colour) => colour,
        other => panic!("colour is not a colour: {other:?}"),
    }
}

/// Set the shared `colour` parameter.
pub fn set_primary(settings: &mut Settings, colour: Rgb) {
    settings.params.set("colour", Value::Colour(colour));
}

/// The `speed` parameter of effects that have one.
pub fn speed(settings: &Settings) -> i32 {
    let spec = *EffectId::WAVE
        .effect()
        .params()
        .iter()
        .find(|spec| spec.id == "speed")
        .unwrap();
    match settings.params.value(&spec) {
        Value::Int(n) => n,
        other => panic!("speed is not a number: {other:?}"),
    }
}

/// The daemon's profiles and the id of the active one, read the way any other
/// client would.
pub fn daemon_profiles(daemon: &TestDaemon) -> (Vec<sidewinder_ipc::ProfileWire>, Option<String>) {
    match sidewinder_ipc::request(
        &daemon.socket,
        &sidewinder_ipc::Request::Profiles,
        Duration::from_secs(5),
    )
    .unwrap()
    {
        sidewinder_ipc::Response::Profiles { profiles, active } => (profiles, active),
        other => panic!("expected the profiles, got {other:?}"),
    }
}

/// The names of the daemon's profiles, in order.
pub fn daemon_names(daemon: &TestDaemon) -> Vec<String> {
    daemon_profiles(daemon)
        .0
        .into_iter()
        .map(|p| p.name)
        .collect()
}
