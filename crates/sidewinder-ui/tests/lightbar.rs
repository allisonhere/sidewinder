// SPDX-License-Identifier: GPL-2.0-or-later
//! What a user can do on the Lightbar screen, driven through the same
//! accessibility tree a screen reader sees.
#![allow(missing_docs)]

mod common;

use egui::accesskit::{Role, Toggled};
use egui::{Key, Modifiers, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use sidewinder_core::{Rgb, Side};
use sidewinder_engine::{EffectId, all};
use sidewinder_ui::model::COLOUR_PRESETS;
use sidewinder_ui::theme::ThemeInput;
use sidewinder_ui::{App, Screen};

const BLACK_MESSAGE: &str = "Black would turn those LEDs off. Pick a visible colour.";

fn lightbar_at(size: Vec2) -> Harness<'static, App> {
    let mut h = common::harness_with(
        size,
        ThemeInput::FALLBACK_DARK,
        sidewinder_ui::theme::AccentChoice::Theme,
    );
    h.state_mut().open(Screen::Lightbar);
    h.run();
    h
}

fn lightbar() -> Harness<'static, App> {
    lightbar_at(Vec2::new(1280.0, 800.0))
}

fn led<'a>(h: &'a Harness<'a, App>, name: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(Role::CheckBox, name)
}

fn is_selected(h: &Harness<'_, App>, name: &str) -> bool {
    led(h, name).accesskit_node().toggled() == Some(Toggled::True)
}

fn selected_count(h: &Harness<'_, App>) -> usize {
    h.query_all_by_role(Role::CheckBox)
        .filter(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|l| l.contains(" LED "))
                && node.accesskit_node().toggled() == Some(Toggled::True)
        })
        .count()
}

fn custom(h: &Harness<'_, App>) -> Vec<((Side, u8), Rgb)> {
    h.state()
        .document()
        .lightbar
        .custom
        .iter()
        .map(|(k, v)| (*k, *v))
        .collect()
}

fn pick_preset(h: &mut Harness<'_, App>, colour: Rgb) {
    h.get_by_role_and_label(Role::RadioButton, &colour.to_string())
        .click();
    h.run();
}

#[test]
fn clicking_an_led_selects_it_and_clicking_again_deselects_it() {
    let mut h = lightbar();
    assert_eq!(selected_count(&h), 0);
    led(&h, "Left LED 3").click();
    h.run();
    assert!(is_selected(&h, "Left LED 3"));
    assert_eq!(selected_count(&h), 1);
    assert!(h.query_by_label_contains("1 LED selected").is_some());

    led(&h, "Left LED 3").click();
    h.run();
    assert_eq!(selected_count(&h), 0);
}

#[test]
fn nothing_is_painted_until_something_is_selected_and_the_panel_says_so() {
    let h = lightbar();
    assert!(
        h.query_by_label("Select one or more LEDs to colour them.")
            .is_some()
    );
    assert!(
        h.get_by_label("Use effect colour")
            .accesskit_node()
            .is_disabled(),
        "no selection, nothing to reset"
    );
    assert!(
        h.get_by_role_and_label(Role::RadioButton, &COLOUR_PRESETS[0].to_string())
            .accesskit_node()
            .is_disabled(),
        "swatches are disabled without a selection"
    );
    assert!(custom(&h).is_empty());
}

#[test]
fn choosing_a_colour_paints_the_selected_leds_straight_into_the_draft() {
    let mut h = lightbar();
    led(&h, "Left LED 2").click();
    h.run();
    led(&h, "Right LED 7").click();
    h.run();
    pick_preset(&mut h, COLOUR_PRESETS[2]);

    assert_eq!(
        custom(&h),
        vec![
            ((Side::Left, 1), COLOUR_PRESETS[2]),
            ((Side::Right, 6), COLOUR_PRESETS[2]),
        ]
    );
    assert_eq!(
        led(&h, "Left LED 2").accesskit_node().value().as_deref(),
        Some("#ff375f"),
        "the segment reports its colour"
    );
    assert_eq!(
        led(&h, "Left LED 1").accesskit_node().value().as_deref(),
        Some("Follows the effect")
    );
    assert!(h.query_by_label("Changes not applied yet").is_some());
}

#[test]
fn shift_click_selects_a_range_within_one_strip() {
    let mut h = lightbar();
    led(&h, "Left LED 2").click();
    h.run();
    led(&h, "Left LED 5").click_modifiers(Modifiers::SHIFT);
    h.run();
    for n in 2..=5 {
        assert!(is_selected(&h, &format!("Left LED {n}")), "LED {n}");
    }
    assert_eq!(selected_count(&h), 4);

    // A range never crosses to the other strip.
    led(&h, "Right LED 8").click_modifiers(Modifiers::SHIFT);
    h.run();
    assert_eq!(selected_count(&h), 5);
    assert!(is_selected(&h, "Right LED 8"));
    assert!(!is_selected(&h, "Right LED 7"));
}

#[test]
fn dragging_across_a_strip_selects_the_range_it_covers() {
    let mut h = lightbar();
    let from = led(&h, "Left LED 3").rect().center();
    let to = led(&h, "Left LED 6").rect().center();
    h.hover_at(from);
    h.run();
    h.drag_at(from);
    h.run();
    h.hover_at(egui::pos2((from.x + to.x) / 2.0, from.y));
    h.run();
    h.hover_at(to);
    h.run();
    h.drop_at(to);
    h.run();
    for n in 3..=6 {
        assert!(is_selected(&h, &format!("Left LED {n}")), "LED {n}");
    }
    assert_eq!(selected_count(&h), 4);
}

#[test]
fn quick_selectors_select_all_one_side_or_none() {
    let mut h = lightbar();
    h.get_by_label("All").click();
    h.run();
    assert_eq!(selected_count(&h), 18);
    h.get_by_label("Right side").click();
    h.run();
    assert_eq!(selected_count(&h), 9);
    assert!(is_selected(&h, "Right LED 1"));
    assert!(!is_selected(&h, "Left LED 1"));
    h.get_by_label("Left side").click();
    h.run();
    assert!(is_selected(&h, "Left LED 9"));
    h.get_by_label("None").click();
    h.run();
    assert_eq!(selected_count(&h), 0);
    assert!(
        h.get_by_label("None").accesskit_node().is_disabled(),
        "nothing left to clear"
    );
}

#[test]
fn ctrl_a_selects_every_led_and_escape_clears_the_selection() {
    let mut h = lightbar();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    assert_eq!(selected_count(&h), 18);
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(selected_count(&h), 0);
}

#[test]
fn arrow_keys_move_between_segments_and_space_toggles() {
    let mut h = lightbar();
    led(&h, "Left LED 1").focus();
    h.run();
    h.key_press(Key::ArrowRight);
    h.run();
    assert!(led(&h, "Left LED 2").is_focused());
    h.key_press(Key::ArrowRight);
    h.run();
    assert!(led(&h, "Left LED 3").is_focused(), "one step per key press");
    h.key_press(Key::ArrowDown);
    h.run();
    assert!(led(&h, "Right LED 3").is_focused());
    h.key_press(Key::ArrowUp);
    h.run();
    assert!(led(&h, "Left LED 3").is_focused());
    h.key_press(Key::End);
    h.run();
    assert!(led(&h, "Left LED 9").is_focused());
    h.key_press(Key::ArrowRight);
    h.run();
    assert!(led(&h, "Left LED 9").is_focused(), "stops at the end");

    h.key_press(Key::Space);
    h.run();
    assert!(is_selected(&h, "Left LED 9"));
    h.key_press(Key::Enter);
    h.run();
    assert!(!is_selected(&h, "Left LED 9"));
}

#[test]
fn shift_arrows_extend_the_selection() {
    let mut h = lightbar();
    led(&h, "Right LED 4").click();
    h.run();
    for _ in 0..2 {
        h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
        h.run();
    }
    assert_eq!(selected_count(&h), 3);
    assert!(is_selected(&h, "Right LED 6"));
}

#[test]
fn the_strips_are_one_tab_stop_so_tab_leaves_them() {
    let mut h = lightbar();
    led(&h, "Left LED 1").focus();
    h.run();
    h.key_press(Key::Tab);
    h.run();
    let any_led_focused = h.query_all_by_role(Role::CheckBox).any(|n| {
        n.accesskit_node()
            .label()
            .is_some_and(|l| l.contains(" LED "))
            && n.is_focused()
    });
    assert!(!any_led_focused, "Tab moves on to the next control");
}

#[test]
fn black_is_refused_with_a_message_and_the_old_colour_stays() {
    let mut h = lightbar();
    h.state_mut()
        .document_mut()
        .lightbar
        .custom
        .insert((Side::Left, 0), COLOUR_PRESETS[1]);
    h.run();
    led(&h, "Left LED 1").click();
    h.run();
    assert!(h.query_by_label(BLACK_MESSAGE).is_none());

    h.get_by_role(Role::TextInput).focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_by_role(Role::TextInput).type_text("#000000");
    h.run();

    assert!(h.query_by_label(BLACK_MESSAGE).is_some());
    assert_eq!(custom(&h), vec![((Side::Left, 0), COLOUR_PRESETS[1])]);

    // A visible colour clears the message and is applied.
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_by_role(Role::TextInput).type_text("#123456");
    h.run();
    assert!(h.query_by_label(BLACK_MESSAGE).is_none());
    assert_eq!(
        custom(&h),
        vec![((Side::Left, 0), Rgb::new(0x12, 0x34, 0x56))]
    );
}

#[test]
fn black_is_refused_for_an_led_that_follows_the_effect_too() {
    let mut h = lightbar();
    led(&h, "Right LED 2").click();
    h.run();
    h.get_by_role(Role::TextInput).focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_by_role(Role::TextInput).type_text("#000000");
    h.run();
    assert!(custom(&h).is_empty(), "no custom colour was created");
    assert!(h.query_by_label(BLACK_MESSAGE).is_some());
}

#[test]
fn use_effect_colour_clears_only_the_selected_leds() {
    let mut h = lightbar();
    for n in [1u8, 2, 3] {
        h.state_mut()
            .document_mut()
            .lightbar
            .custom
            .insert((Side::Left, n - 1), COLOUR_PRESETS[3]);
    }
    h.run();
    led(&h, "Left LED 2").click();
    h.run();
    h.get_by_label("Use effect colour").click();
    h.run();
    assert_eq!(
        custom(&h),
        vec![
            ((Side::Left, 0), COLOUR_PRESETS[3]),
            ((Side::Left, 2), COLOUR_PRESETS[3]),
        ]
    );
    assert!(
        h.get_by_label("Use effect colour")
            .accesskit_node()
            .is_disabled(),
        "the selected LED follows the effect now"
    );
}

#[test]
fn sync_all_with_keyboard_clears_every_custom_colour() {
    let mut h = lightbar();
    assert!(
        h.get_by_label("Sync all with keyboard")
            .accesskit_node()
            .is_disabled()
    );
    for (side, index) in [(Side::Left, 0), (Side::Right, 4)] {
        h.state_mut()
            .document_mut()
            .lightbar
            .custom
            .insert((side, index), COLOUR_PRESETS[0]);
    }
    h.run();
    h.get_by_label("Sync all with keyboard").click();
    h.run();
    assert!(custom(&h).is_empty());
}

#[test]
fn mirroring_paints_the_same_index_on_the_other_strip() {
    let mut h = lightbar();
    led(&h, "Left LED 3").click();
    h.run();
    h.get_by_label("Mirror to the other side").click();
    h.run();
    pick_preset(&mut h, COLOUR_PRESETS[4]);
    assert_eq!(
        custom(&h),
        vec![
            ((Side::Left, 2), COLOUR_PRESETS[4]),
            ((Side::Right, 2), COLOUR_PRESETS[4]),
        ]
    );
    // Clearing mirrors too.
    h.get_by_label("Use effect colour").click();
    h.run();
    assert!(custom(&h).is_empty());
}

#[test]
fn without_mirroring_only_the_selected_strip_changes() {
    let mut h = lightbar();
    led(&h, "Left LED 3").click();
    h.run();
    pick_preset(&mut h, COLOUR_PRESETS[4]);
    assert_eq!(custom(&h), vec![((Side::Left, 2), COLOUR_PRESETS[4])]);
}

#[test]
fn the_notice_names_the_effect_only_when_it_hides_custom_underglow() {
    let mut h = lightbar();
    assert!(h.query_by_label_contains("runs the whole board").is_none());

    h.state_mut().draft_mut().effect = EffectId::WAVE;
    h.run();
    assert!(h.query_by_label("Wave runs the whole board").is_some());
    assert!(
        h.query_by_label_contains("only sent with Static and Custom keys")
            .is_some()
    );
    // It is a notice, not a lock: editing still works.
    led(&h, "Left LED 1").click();
    h.run();
    pick_preset(&mut h, COLOUR_PRESETS[0]);
    assert_eq!(custom(&h).len(), 1);

    h.state_mut().draft_mut().effect = EffectId::DIRECT;
    h.run();
    assert!(h.query_by_label_contains("runs the whole board").is_none());
}

#[test]
fn the_selection_survives_leaving_the_screen() {
    let mut h = lightbar();
    led(&h, "Right LED 5").click();
    h.run();
    h.state_mut().open(Screen::Lighting);
    h.run();
    h.state_mut().open(Screen::Lightbar);
    h.run();
    assert!(is_selected(&h, "Right LED 5"));
}

#[test]
fn every_segment_is_a_comfortable_target_even_in_a_narrow_window() {
    for size in [
        Vec2::new(1280.0, 720.0),
        Vec2::new(960.0, 640.0),
        Vec2::new(629.0, 691.0),
    ] {
        let h = lightbar_at(size);
        for side in ["Left", "Right"] {
            for n in 1..=9 {
                let rect = led(&h, &format!("{side} LED {n}")).rect();
                assert!(
                    rect.width() >= 36.0 && rect.height() >= 36.0,
                    "{side} LED {n} is {}x{} at {size:?}",
                    rect.width(),
                    rect.height()
                );
            }
        }
    }
}

#[test]
fn every_state_fits_without_scrolling_at_common_desktop_sizes() {
    for (width, height) in common::FIT_SIZES {
        let mut h = lightbar_at(Vec2::new(width, height));
        let check = |h: &Harness<'_, App>, state: &str| {
            assert!(
                !h.state().overflows(),
                "{state} scrolls at {width}x{height}"
            );
        };
        check(&h, "empty selection");

        for effect in all() {
            h.state_mut().draft_mut().effect = effect.id();
            h.run();
            check(&h, effect.name());
        }
        // The tallest page: a notice, a selection with mixed colours, the
        // mirror option and the black message.
        h.state_mut().draft_mut().effect = EffectId::WAVE;
        h.state_mut()
            .document_mut()
            .lightbar
            .custom
            .insert((Side::Left, 0), COLOUR_PRESETS[2]);
        h.run();
        h.get_by_label("All").click();
        h.run();
        check(&h, "everything selected");
        h.get_by_role(Role::TextInput).focus();
        h.run();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.run();
        h.get_by_role(Role::TextInput).type_text("#000000");
        h.run();
        assert!(h.query_by_label(BLACK_MESSAGE).is_some());
        check(&h, "black refused");
    }
}
