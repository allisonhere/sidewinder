// SPDX-License-Identifier: GPL-2.0-or-later
//! What the window remembers between runs, and following an Omarchy theme
//! switch while it stays open.
#![allow(missing_docs)]

mod common;

use std::path::{Path, PathBuf};

use egui::Vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sidewinder_core::Rgb;
use sidewinder_engine::EffectId;
use sidewinder_ui::App;
use sidewinder_ui::state::{Remembered, Storage};
use sidewinder_ui::theme::{AccentChoice, Appearance, ManualMode, ThemeInput, ThemeSource};

fn app_with(socket: PathBuf, state: &Path, appearance: Appearance) -> Harness<'static, App> {
    let state = state.to_owned();
    let mut h = Harness::builder()
        .with_size(Vec2::new(1180.0, 760.0))
        .build_eframe(move |cc| {
            let mut app = App::with_appearance(
                &cc.egui_ctx,
                appearance,
                Some(ThemeInput::FALLBACK_DARK),
                socket,
            );
            app.restore(&cc.egui_ctx, Storage::at(state.join("ui.json")));
            app
        });
    common::settle(&mut h);
    h
}

fn offline_app(state: &Path) -> Harness<'static, App> {
    app_with(common::no_daemon(), state, Appearance::default())
}

/// Let the save delay pass: each frame is a quarter of a second of test time.
fn wait_for_save(h: &mut Harness<'_, App>) {
    for _ in 0..8 {
        h.step();
    }
}

#[test]
fn nothing_is_written_until_something_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = offline_app(dir.path());
    wait_for_save(&mut h);
    assert!(!dir.path().join("ui.json").exists());
}

#[test]
fn the_draft_comes_back_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut h = offline_app(dir.path());
        h.state_mut().draft_mut().effect = EffectId::DIRECT;
        h.state_mut().draft_mut().brightness = 77;
        h.state_mut()
            .document_mut()
            .matrix
            .painted
            .insert((2, 5), Rgb::new(255, 0, 0));
        wait_for_save(&mut h);
    }
    assert!(
        dir.path().join("ui.json").exists(),
        "written after the delay"
    );

    let h = offline_app(dir.path());
    assert_eq!(h.state().draft().effect, EffectId::DIRECT);
    assert_eq!(h.state().draft().brightness, 77);
    assert_eq!(
        h.state().document().matrix.painted.get(&(2, 5)),
        Some(&Rgb::new(255, 0, 0))
    );
}

#[test]
fn the_chosen_appearance_comes_back_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    {
        let light = Appearance {
            source: ThemeSource::Manual,
            manual_mode: ManualMode::Light,
            accent: AccentChoice::Custom(Rgb::new(0x80, 0, 0xff)),
        };
        let mut h = app_with(common::no_daemon(), dir.path(), light);
        h.state_mut().draft_mut().brightness = 60; // something to make it write
        wait_for_save(&mut h);
    }
    let h = offline_app(dir.path());
    assert!(!h.state().palette().dark, "the light theme is back");
    let file = std::fs::read_to_string(dir.path().join("ui.json")).unwrap();
    assert!(file.contains("\"accent\": \"#8000ff\""), "{file}");
}

#[test]
fn an_edited_file_with_unsafe_values_starts_the_window_safely() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = Remembered::from_json(&offline_state_text()).unwrap();
    state.draft.lighting.brightness = 80;
    let text = state
        .to_json()
        .replace("\"brightness\": 80", "\"brightness\": 3");
    assert!(text.contains("\"brightness\": 3"));
    std::fs::write(dir.path().join("ui.json"), text).unwrap();

    let h = offline_app(dir.path());
    assert!(h.state().draft().brightness >= sidewinder_ui::model::MIN_BRIGHTNESS);
}

fn offline_state_text() -> String {
    let dir = tempfile::tempdir().unwrap();
    let mut h = offline_app(dir.path());
    h.state_mut().draft_mut().brightness = 50;
    wait_for_save(&mut h);
    std::fs::read_to_string(dir.path().join("ui.json")).unwrap()
}

#[test]
fn a_damaged_file_is_kept_and_the_window_starts_normally() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("ui.json"), "{ nonsense").unwrap();
    let h = offline_app(dir.path());
    assert_eq!(h.state().draft().effect, EffectId::STATIC);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("ui.json.corrupt")).unwrap(),
        "{ nonsense"
    );
}

#[test]
fn a_restored_draft_is_pending_unless_it_matches_what_the_keyboard_shows() {
    let daemon = common::TestDaemon::start();
    // The keyboard already shows a wave at 55%.
    let mut wave =
        sidewinder_ipc::SettingsWire::from_settings(&sidewinder_engine::Settings::default());
    wave.effect = "wave".to_owned();
    wave.brightness = 55;
    let sent = sidewinder_ipc::request(
        &daemon.socket,
        &sidewinder_ipc::Request::Apply {
            settings: wave,
            overrides: sidewinder_ipc::OverridesWire::default(),
        },
        std::time::Duration::from_secs(5),
    )
    .unwrap();
    assert!(matches!(sent, sidewinder_ipc::Response::Applied { .. }));

    // A draft left over from last time that is the same wave.
    let matching = tempfile::tempdir().unwrap();
    let mut state = Remembered::from_json(&offline_state_text()).unwrap();
    state.draft.lighting.effect = EffectId::WAVE;
    state.draft.lighting.brightness = 55;
    std::fs::write(matching.path().join("ui.json"), state.to_json()).unwrap();
    let h = app_with(
        daemon.socket.clone(),
        matching.path(),
        Appearance::default(),
    );
    assert!(
        h.query_by_label("Matches the last applied settings")
            .is_some(),
        "the same as the keyboard shows"
    );

    // One that differs stays a change waiting to be applied.
    let differing = tempfile::tempdir().unwrap();
    state.draft.lighting.brightness = 90;
    std::fs::write(differing.path().join("ui.json"), state.to_json()).unwrap();
    let h = app_with(
        daemon.socket.clone(),
        differing.path(),
        Appearance::default(),
    );
    assert!(h.query_by_label("Changes not applied yet").is_some());
    assert_eq!(h.state().draft().brightness, 90, "the draft is kept");
    assert_eq!(h.state().applied().brightness, 55);
}

#[test]
fn an_omarchy_theme_switch_is_followed_while_the_window_stays_open() {
    let dir = tempfile::tempdir().unwrap();
    let theme = dir.path().join("current/theme");
    std::fs::create_dir_all(&theme).unwrap();
    let write = |colours: &str, generation: &str| {
        std::fs::write(theme.join("colors.toml"), colours).unwrap();
        std::fs::write(dir.path().join("current/theme.generation"), generation).unwrap();
    };
    write(
        "accent = \"#00aaff\"\nbackground = \"#0a0f1a\"\nforeground = \"#a8dfff\"\n",
        "1",
    );

    let state = tempfile::tempdir().unwrap();
    let theme_dir = theme.clone();
    let mut h = Harness::builder()
        .with_size(Vec2::new(1180.0, 760.0))
        .build_eframe(move |cc| {
            let mut app = App::with_appearance(
                &cc.egui_ctx,
                Appearance::default(),
                None,
                common::no_daemon(),
            );
            app.restore(&cc.egui_ctx, Storage::at(state.path().join("ui.json")));
            app.follow_theme_in(&cc.egui_ctx, theme_dir);
            app
        });
    common::settle(&mut h);
    assert!(h.state().palette().dark);

    write(
        "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nmode = \"light\"\n",
        "2",
    );
    for _ in 0..24 {
        h.step();
        if !h.state().palette().dark {
            break;
        }
    }
    assert!(
        !h.state().palette().dark,
        "the window switched to the light theme"
    );
}
