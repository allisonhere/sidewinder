// SPDX-License-Identifier: GPL-2.0-or-later
//! What a user can do on the Lighting screen, driven through the same
//! accessibility tree a screen reader sees.
#![allow(missing_docs)]

use egui::accesskit::Role;
mod common;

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
            )
        });
    harness.run();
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
    let mut h = harness();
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
    h.run();
    assert_eq!(h.state().applied().effect, EffectId::REACTIVE);
    assert!(
        h.query_by_label_contains("Applied (design preview")
            .is_some()
    );
}

#[test]
fn ctrl_enter_applies() {
    let mut h = harness();
    h.get_by_role_and_label(Role::RadioButton, "Starlight")
        .click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    h.run();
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

    h.state_mut().draft_mut().effect = EffectId::WAVE;
    h.step();
    h.step();
    assert!(h.ctx.has_requested_repaint(), "a wave must keep moving");

    h.state_mut().draft_mut().effect = EffectId::STATIC;
    h.run();
    assert!(
        !h.ctx.has_requested_repaint(),
        "a still effect must let the window idle"
    );

    sidewinder_ui::preview::set_animation(&h.ctx, false);
    h.state_mut().draft_mut().effect = EffectId::WAVE;
    h.run();
    assert!(
        !h.ctx.has_requested_repaint(),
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
