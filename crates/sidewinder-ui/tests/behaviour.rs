// SPDX-License-Identifier: GPL-2.0-or-later
//! What a user can do on the Lighting screen, driven through the same
//! accessibility tree a screen reader sees.
#![allow(missing_docs)]

use egui::accesskit::Role;
mod common;

use sidewinder_backend::Call;

use egui::{Key, Modifiers, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sidewinder_core::Rgb;
use sidewinder_engine::EffectId;
use sidewinder_ui::App;
use sidewinder_ui::model::MIN_BRIGHTNESS;
use sidewinder_ui::theme::{Appearance, ThemeInput};

fn harness() -> Harness<'static, App> {
    let mut harness = Harness::builder()
        .with_size(Vec2::new(1180.0, 760.0))
        .build_eframe(|cc| {
            App::with_appearance(
                &cc.egui_ctx,
                Appearance::default(),
                Some(ThemeInput::FALLBACK_DARK),
                common::no_daemon(),
            )
        });
    common::settle(&mut harness);
    harness
}

#[test]
fn choosing_an_effect_selects_it_and_marks_changes_unapplied() {
    let mut h = harness();
    assert_eq!(h.state().draft().effect, EffectId::STATIC);
    assert!(
        h.query_by_label("Matches the last applied settings")
            .is_some()
    );

    h.get_by_role_and_label(Role::RadioButton, "Wave").click();
    h.run();

    assert_eq!(h.state().draft().effect, EffectId::WAVE);
    assert!(h.query_by_label("Changes not applied yet").is_some());
}

#[test]
fn the_effect_controls_follow_the_effect() {
    let mut h = harness();
    // Static has no speed or direction.
    assert!(h.query_by_role_and_label(Role::Slider, "Speed").is_none());
    assert!(
        h.query_by_role_and_label(Role::Slider, "Brightness")
            .is_some()
    );

    h.get_by_role_and_label(Role::RadioButton, "Wave").click();
    h.run();

    assert!(h.query_by_role_and_label(Role::Slider, "Speed").is_some());
    assert!(
        h.query_by_role_and_label(Role::RadioButton, "Right")
            .is_some()
    );
}

#[test]
fn brightness_cannot_be_set_below_the_floor_from_the_keyboard() {
    let mut h = harness();
    h.state_mut().draft_mut().brightness = 70;
    h.run();

    h.get_by_role_and_label(Role::Slider, "Brightness").focus();
    h.run();
    h.key_press(Key::Home);
    h.run();
    assert_eq!(h.state().draft().brightness, MIN_BRIGHTNESS);

    // Pushing further down stays at the floor.
    for _ in 0..3 {
        h.key_press(Key::ArrowLeft);
        h.run();
    }
    assert_eq!(h.state().draft().brightness, MIN_BRIGHTNESS);

    h.key_press(Key::End);
    h.run();
    assert_eq!(h.state().draft().brightness, 100);
}

#[test]
fn clicking_the_slider_track_below_the_floor_clamps_to_the_floor() {
    let mut h = harness();
    let rect = h.get_by_role_and_label(Role::Slider, "Brightness").rect();
    let far_left = egui::pos2(rect.left() + 1.0, rect.center().y);
    h.hover_at(far_left);
    h.run();
    h.drag_at(far_left);
    h.run();
    h.drop_at(far_left);
    h.run();
    assert_eq!(h.state().draft().brightness, MIN_BRIGHTNESS);
}

#[test]
fn applying_records_the_settings_and_revert_restores_them() {
    let daemon = common::TestDaemon::start();
    let mut h = common::harness_online(&daemon);
    h.get_by_role_and_label(Role::RadioButton, "Breathing")
        .click();
    h.run();
    h.get_by_label("Revert").click();
    h.run();
    assert_eq!(
        h.state().draft().effect,
        EffectId::STATIC,
        "revert goes back to the applied settings"
    );

    h.get_by_role_and_label(Role::RadioButton, "Reactive")
        .click();
    h.run();
    h.get_by_label("Apply to keyboard").click();
    common::settle(&mut h);
    assert_eq!(h.state().applied().effect, EffectId::REACTIVE);
    assert!(
        h.query_by_label_contains("Applied to the keyboard")
            .is_some()
    );
    let sent = daemon.backend.recorded();
    assert!(
        sent.iter()
            .any(|c| matches!(c, Call::ApplyFirmware(s) if s.effect == EffectId::REACTIVE)),
        "the daemon was asked to send it: {sent:?}"
    );
}

#[test]
fn ctrl_enter_applies() {
    let daemon = common::TestDaemon::start();
    let mut h = common::harness_online(&daemon);
    h.get_by_role_and_label(Role::RadioButton, "Starlight")
        .click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    common::settle(&mut h);
    assert_eq!(h.state().applied().effect, EffectId::STARLIGHT);
}

#[test]
fn the_hex_field_changes_the_colour_only_once_it_is_valid() {
    let mut h = harness();
    let before = common::primary(h.state().draft());
    let field = h.get_by_role(Role::TextInput);
    field.focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_by_role(Role::TextInput).type_text("#ff00");
    h.run();
    assert_eq!(
        common::primary(h.state().draft()),
        before,
        "an incomplete colour is ignored"
    );
    assert!(
        h.query_by_label_contains("six hex digits").is_some(),
        "the user is told what is wrong"
    );

    h.get_by_role(Role::TextInput).type_text("00");
    h.run();
    assert_eq!(
        common::primary(h.state().draft()),
        Rgb::new(0xff, 0x00, 0x00)
    );
}

#[test]
fn choosing_light_in_appearance_switches_the_palette() {
    let mut h = harness();
    assert!(h.state().palette().dark);
    h.get_by_label("Appearance").click();
    h.run();
    h.get_by_label("Light").click();
    h.run();
    assert!(!h.state().palette().dark);
}

#[test]
fn the_keyboard_preview_has_a_spoken_description() {
    let h = harness();
    assert!(
        h.query_by_label_contains("Keyboard preview: Static, 65% brightness")
            .is_some()
    );
}

#[test]
fn every_effect_fits_without_scrolling_at_common_desktop_sizes() {
    use sidewinder_engine::all;
    for (width, height) in common::FIT_SIZES {
        let mut h = Harness::builder()
            .with_size(Vec2::new(width, height))
            .build_eframe(|cc| {
                App::with_appearance(
                    &cc.egui_ctx,
                    Appearance::default(),
                    Some(ThemeInput::FALLBACK_DARK),
                    common::no_daemon(),
                )
            });
        for effect in all() {
            h.state_mut().draft_mut().effect = effect.id();
            h.run();
            assert!(
                !h.state().overflows(),
                "{} scrolls at {width}x{height}",
                effect.name()
            );
        }
    }
}

#[test]
fn an_animated_effect_keeps_the_preview_repainting_and_a_still_one_goes_idle() {
    let mut h = harness();
    sidewinder_ui::preview::set_animation(&h.ctx, true);

    // The app also wakes now and then to ask the daemon for its status, so
    // "idle" means: running frames settles, it does not repaint back to back.
    h.state_mut().draft_mut().effect = EffectId::WAVE;
    assert!(h.run_ok().is_none(), "a wave must keep moving");

    h.state_mut().draft_mut().effect = EffectId::STATIC;
    assert!(
        h.run_ok().is_some(),
        "a still effect must let the window idle"
    );

    sidewinder_ui::preview::set_animation(&h.ctx, false);
    h.state_mut().draft_mut().effect = EffectId::WAVE;
    assert!(
        h.run_ok().is_some(),
        "with animation off nothing repaints on its own"
    );
}

#[test]
fn black_is_refused_as_an_effect_colour() {
    let mut h = harness();
    let before = common::primary(h.state().draft());
    let field = h.get_by_role(Role::TextInput);
    field.focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_by_role(Role::TextInput).type_text("#000000");
    h.run();

    assert_eq!(
        common::primary(h.state().draft()),
        before,
        "black never reaches the settings"
    );
    assert!(
        h.query_by_label_contains("Black would turn the keys off")
            .is_some()
    );
}

#[test]
fn applying_without_the_service_says_so_and_keeps_the_changes() {
    let mut h = harness();
    h.get_by_role_and_label(Role::RadioButton, "Wave").click();
    h.run();
    h.get_by_label("Apply to keyboard").click();
    common::settle(&mut h);

    assert!(
        h.state()
            .apply_error()
            .is_some_and(|e| e.starts_with("Can't reach"))
    );
    assert!(
        h.query_by_label_contains("Not applied: Can't reach")
            .is_some()
    );
    assert_eq!(
        h.state().applied().effect,
        EffectId::STATIC,
        "nothing was applied"
    );
    assert_eq!(
        h.state().draft().effect,
        EffectId::WAVE,
        "the choice is kept"
    );
    assert_eq!(h.query_all_by_label("Service not running").count(), 1);
}

#[test]
fn a_failure_on_the_keyboard_is_shown_and_applying_can_be_retried() {
    let daemon = common::TestDaemon::start();
    let mut h = common::harness_online(&daemon);
    h.get_by_role_and_label(Role::RadioButton, "Wave").click();
    // The status poll also looks at the keyboard and would use the failure up.
    // Queue it right after a poll, so the next one is seconds away.
    let polls = || {
        daemon
            .backend
            .recorded()
            .iter()
            .filter(|c| matches!(c, Call::Detect))
            .count()
    };
    let seen = polls();
    while polls() == seen {
        h.run();
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    common::settle(&mut h);

    daemon
        .backend
        .fail_next(sidewinder_backend::BackendError::CommandFailed {
            what: "openrgb".to_owned(),
            exit_code: Some(1),
            stderr: "no device".to_owned(),
        });
    h.get_by_label("Apply to keyboard").click();
    common::settle(&mut h);
    assert!(h.query_by_label_contains("Not applied:").is_some());
    assert_eq!(h.state().applied().effect, EffectId::STATIC);

    h.get_by_label("Apply to keyboard").click();
    common::settle(&mut h);
    assert!(h.state().apply_error().is_none());
    assert_eq!(
        h.state().applied().effect,
        EffectId::WAVE,
        "the retry worked"
    );
}

#[test]
fn painted_keys_travel_with_the_apply() {
    use sidewinder_engine::Layout;

    let daemon = common::TestDaemon::start();
    let mut h = common::harness_online(&daemon);
    h.state_mut().draft_mut().effect = EffectId::DIRECT;
    h.state_mut()
        .document_mut()
        .matrix
        .painted
        .insert((2, 5), Rgb::new(255, 0, 0));
    h.run();
    h.get_by_label("Apply to keyboard").click();
    common::settle(&mut h);

    let sent = daemon.backend.recorded();
    let Some(Call::SendFrame(frame)) = sent.iter().find(|c| matches!(c, Call::SendFrame(_))) else {
        panic!("a frame was expected: {sent:?}");
    };
    let layout = Layout::from_device(&sidewinder_devices::builtin()[0]);
    assert_ne!(
        frame.get(layout.index(2, 5)),
        frame.get(layout.index(2, 6)),
        "the painted key differs from its neighbour"
    );
}

#[test]
fn the_app_starts_from_what_the_keyboard_already_shows() {
    let daemon = common::TestDaemon::start();
    // Something applied before the window opened, for example by sidewinderctl.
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

    let h = common::harness_online(&daemon);
    assert_eq!(h.state().draft().effect, EffectId::WAVE);
    assert_eq!(h.state().draft().brightness, 55);
    assert!(
        h.query_by_label("Matches the last applied settings")
            .is_some()
    );
}

#[test]
fn opening_the_app_sends_nothing_to_the_keyboard() {
    let daemon = common::TestDaemon::start();
    let mut h = common::harness_online(&daemon);
    for screen in [
        sidewinder_ui::Screen::Matrix,
        sidewinder_ui::Screen::Lightbar,
        sidewinder_ui::Screen::Profiles,
        sidewinder_ui::Screen::Device,
        sidewinder_ui::Screen::Lighting,
    ] {
        h.state_mut().open(screen);
        h.run();
    }
    assert!(
        daemon
            .backend
            .recorded()
            .iter()
            .all(|c| matches!(c, Call::Detect)),
        "only looking: {:?}",
        daemon.backend.recorded()
    );
}
