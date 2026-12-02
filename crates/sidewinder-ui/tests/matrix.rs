// SPDX-License-Identifier: GPL-2.0-or-later
//! The Matrix screen: painting keys, from the keyboard and the pointer.
#![allow(missing_docs)]

mod common;

use egui::accesskit::Role;
use egui::{Key, Modifiers, Vec2};
use egui_kittest::kittest::Queryable;
use sidewinder_core::Rgb;
use sidewinder_engine::EffectId;
use sidewinder_ui::model::COLOUR_PRESETS;
use sidewinder_ui::{App, Screen};

use common::{FIT_SIZES, harness, harness_with};
use sidewinder_ui::theme::{AccentChoice, ThemeInput};

fn matrix_harness() -> egui_kittest::Harness<'static, App> {
    let mut h = harness();
    h.state_mut().open(Screen::Matrix);
    h.state_mut().draft_mut().effect = EffectId::DIRECT;
    h.run();
    h
}

fn focus_canvas(h: &mut egui_kittest::Harness<'static, App>) {
    h.get_by_label_contains("Keyboard editor").focus();
    h.run();
}

fn painted(h: &egui_kittest::Harness<'static, App>) -> Vec<(u8, u8)> {
    h.state()
        .document()
        .matrix
        .painted
        .keys()
        .copied()
        .collect()
}

#[test]
fn space_paints_the_key_under_the_keyboard_cursor_and_arrows_move_it() {
    let mut h = matrix_harness();
    focus_canvas(&mut h);

    h.key_press(Key::Space);
    h.run();
    assert_eq!(painted(&h), vec![(0, 1)], "the cursor starts on Esc");
    assert_eq!(h.state().document().key_colour(0, 1), COLOUR_PRESETS[0]);

    h.key_press(Key::ArrowRight);
    h.run();
    h.key_press(Key::Space);
    h.run();
    assert_eq!(painted(&h), vec![(0, 1), (0, 2)], "right of Esc is F1");

    // Down from F1 lands in the number row, not outside the board.
    h.key_press(Key::ArrowDown);
    h.run();
    h.key_press(Key::Space);
    h.run();
    assert!(painted(&h).iter().any(|&(row, _)| row == 1));
}

#[test]
fn undo_and_redo_step_through_strokes() {
    let mut h = matrix_harness();
    focus_canvas(&mut h);
    h.key_press(Key::Space);
    h.run();
    h.key_press(Key::ArrowRight);
    h.run();
    h.key_press(Key::Space);
    h.run();
    assert_eq!(painted(&h).len(), 2);

    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(painted(&h), vec![(0, 1)]);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run();
    assert_eq!(painted(&h).len(), 2);
}

#[test]
fn clicking_and_dragging_paint_keys_with_the_chosen_colour() {
    let mut h = matrix_harness();
    h.get_by_role_and_label(Role::RadioButton, "Paint colour #ff375f")
        .click();
    h.run();

    // Esc and its neighbours sit along the top row of the editor.
    let area = h.get_by_label_contains("Keyboard editor").rect();
    let unit = (area.width() / 16.0).min(44.0).floor();
    let left = (area.center().x - 16.0 * unit / 2.0).round();
    let key = |n: f32| egui::pos2(left + (n + 0.5) * unit, area.top() + unit / 2.0);

    h.hover_at(key(0.0));
    h.run();
    h.drag_at(key(0.0));
    h.run();
    h.hover_at(key(2.0));
    h.run();
    h.drop_at(key(2.0));
    h.run();

    let cells = painted(&h);
    assert!(
        cells.len() >= 3,
        "dragging across Esc..F2 paints each key, got {cells:?}"
    );
    for cell in cells {
        assert_eq!(
            h.state().document().key_colour(cell.0, cell.1),
            Rgb::new(0xff, 0x37, 0x5f)
        );
    }
}

#[test]
fn black_is_refused_as_a_paint_colour() {
    let mut h = matrix_harness();
    let field = h.get_all_by_role(Role::TextInput).next().unwrap();
    field.focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_all_by_role(Role::TextInput)
        .next()
        .unwrap()
        .type_text("#000000");
    h.run();

    assert!(
        h.query_by_label_contains("Black would turn keys off")
            .is_some()
    );
    focus_canvas(&mut h);
    h.key_press(Key::Space);
    h.run();
    assert_ne!(h.state().document().key_colour(0, 1), Rgb::BLACK);
}

#[test]
fn fill_all_sets_the_base_and_clear_painting_returns_painted_keys_to_it() {
    let mut h = matrix_harness();
    focus_canvas(&mut h);
    h.key_press(Key::Space);
    h.run();
    assert_eq!(painted(&h).len(), 1);

    h.get_by_label("Clear painting").click();
    h.run();
    assert!(painted(&h).is_empty());

    h.get_by_role_and_label(Role::RadioButton, "Paint colour #44ff88")
        .click();
    h.run();
    h.get_by_label("Fill all keys").click();
    h.run();
    assert_eq!(
        h.state().document().base_colour(),
        Rgb::new(0x44, 0xff, 0x88)
    );
    assert!(painted(&h).is_empty());
    // Undo brings the old base back.
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_ne!(
        h.state().document().base_colour(),
        Rgb::new(0x44, 0xff, 0x88)
    );
}

#[test]
fn painting_a_key_switches_to_custom_keys_and_says_so() {
    let daemon = common::TestDaemon::start();
    let mut h = common::harness_online(&daemon);
    h.state_mut().open(Screen::Matrix);
    h.run();
    assert_eq!(h.state().draft().effect, EffectId::STATIC);
    assert!(
        h.query_by_label_contains("Painted keys are only sent with Custom keys")
            .is_some()
    );

    focus_canvas(&mut h);
    h.key_press(Key::Space);
    h.run();
    assert_eq!(
        h.state().draft().effect,
        EffectId::DIRECT,
        "painting switched it"
    );
    assert!(
        h.query_by_label_contains("Switched the effect from Static to Custom keys")
            .is_some()
    );
    assert!(
        h.query_by_label_contains("Painted keys are only sent with Custom keys")
            .is_none()
    );

    // What the user painted is what the keyboard gets.
    h.get_by_label("Apply to keyboard").click();
    common::settle(&mut h);
    let sent = daemon.backend.recorded();
    assert!(
        sent.iter()
            .any(|c| matches!(c, sidewinder_backend::Call::SendFrame(_))),
        "a frame with the painted key was sent: {sent:?}"
    );
}

#[test]
fn choosing_another_effect_afterwards_still_offers_custom_keys() {
    let mut h = harness();
    h.state_mut().open(Screen::Matrix);
    h.run();
    focus_canvas(&mut h);
    h.key_press(Key::Space);
    h.run();
    h.state_mut().draft_mut().effect = EffectId::WAVE;
    h.run();
    assert!(
        h.query_by_label_contains(
            "The effect is Wave. Painted keys are only sent with Custom keys"
        )
        .is_some()
    );
    assert!(h.query_by_label_contains("Switched the effect").is_none());
    h.get_by_label("Use Custom keys").click();
    h.run();
    assert_eq!(h.state().draft().effect, EffectId::DIRECT);
}

#[test]
fn fits_without_scrolling_at_common_desktop_sizes() {
    for (width, height) in FIT_SIZES {
        for effect in [EffectId::DIRECT, EffectId::WAVE] {
            let mut h = harness_with(
                Vec2::new(width, height),
                ThemeInput::FALLBACK_DARK,
                AccentChoice::Theme,
            );
            h.state_mut().open(Screen::Matrix);
            h.state_mut().draft_mut().effect = effect;
            h.run();
            assert!(
                !h.state().overflows(),
                "Matrix scrolls at {width}x{height} with {effect:?}"
            );
        }
    }
}
