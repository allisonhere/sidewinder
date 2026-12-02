// SPDX-License-Identifier: GPL-2.0-or-later
//! What a user can do on the Profiles screen, driven through the same
//! accessibility tree a screen reader sees.
#![allow(missing_docs)]

mod common;

use egui::accesskit::{Role, Toggled};
use egui::{Key, Modifiers, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use sidewinder_backend::Call;
use sidewinder_core::Rgb;
use sidewinder_engine::EffectId;
use sidewinder_ui::model::MIN_BRIGHTNESS;
use sidewinder_ui::theme::{AccentChoice, ThemeInput};
use sidewinder_ui::{App, Screen};

const SEED: [&str; 4] = ["Allie Daily", "Night Desk", "Focus Wave", "Allie's Rainbow"];

/// The Profiles screen on a daemon, in a window of `size`, with the daemon's
/// list loaded.
fn open_at(daemon: &common::TestDaemon, size: Vec2) -> Harness<'static, App> {
    let mut h = common::harness_online_sized(daemon, size);
    h.state_mut().open(Screen::Profiles);
    common::settle(&mut h);
    h
}

fn open_profiles(daemon: &common::TestDaemon) -> Harness<'static, App> {
    open_at(daemon, Vec2::new(1280.0, 800.0))
}

fn click_button(h: &mut Harness<'_, App>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    common::settle(h);
}

fn pick(h: &mut Harness<'_, App>, name: &str) {
    h.get_by_role_and_label(Role::RadioButton, name).click();
    h.run();
}

/// Names of every row in the list, top to bottom.
fn rows(h: &Harness<'_, App>) -> Vec<String> {
    h.query_all_by_role(Role::RadioButton)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

/// The row that is selected.
fn selected(h: &Harness<'_, App>) -> String {
    h.query_all_by_role(Role::RadioButton)
        .find(|node| node.accesskit_node().toggled() == Some(Toggled::True))
        .and_then(|node| node.accesskit_node().label())
        .expect("one row is selected")
}

/// What the row says about its profile ("Static, 72%", plus "Active").
fn summary(h: &Harness<'_, App>, name: &str) -> String {
    h.get_by_role_and_label(Role::RadioButton, name)
        .value()
        .unwrap_or_default()
}

fn type_in(h: &mut Harness<'_, App>, field: &str, text: &str) {
    h.get_by_label(field).focus();
    h.run();
    h.get_by_label(field).type_text(text);
    h.run();
}

fn save_as(h: &mut Harness<'_, App>, name: &str) {
    type_in(h, "New profile name", name);
    click_button(h, "Save profile");
}

fn has_text(h: &Harness<'_, App>, text: &str) -> bool {
    h.query_by_label_contains(text).is_some()
}

fn assert_fits(h: &mut Harness<'_, App>, what: &str) {
    for (width, height) in common::FIT_SIZES {
        h.set_size(Vec2::new(width, height));
        h.run();
        assert!(
            !h.state().overflows(),
            "{what}: the page scrolls at {width}x{height}"
        );
    }
}

#[test]
fn the_seed_profiles_are_listed_with_their_effect_and_brightness() {
    let daemon = common::TestDaemon::start();
    let h = open_profiles(&daemon);
    assert_eq!(rows(&h), SEED);
    assert!(summary(&h, "Allie Daily").starts_with("Static, 72%"));
    assert!(summary(&h, "Focus Wave").starts_with("Wave, 55%"));
    assert!(summary(&h, "Allie's Rainbow").starts_with("Spectrum cycling, 100%"));
    // The old app stored 28, which is below the floor.
    assert_eq!(
        summary(&h, "Night Desk").split(',').nth(1).map(str::trim),
        Some(format!("{MIN_BRIGHTNESS}%").as_str())
    );
    assert_eq!(selected(&h), "Allie Daily");
}

#[test]
fn choosing_a_profile_shows_it_without_changing_the_draft() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    let before = h.state().draft().effect;
    pick(&mut h, "Night Desk");
    assert_eq!(selected(&h), "Night Desk");
    assert!(has_text(&h, "#a78bfa"), "its first colour is shown");
    assert!(has_text(&h, "#ff375f"), "its second colour is shown");
    assert_eq!(h.state().draft().effect, before, "browsing loads nothing");
}

#[test]
fn using_a_profile_loads_it_and_sends_it_to_the_keyboard() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    pick(&mut h, "Focus Wave");
    click_button(&mut h, "Use profile");

    let draft = h.state().draft().clone();
    assert_eq!(draft.effect, EffectId::WAVE);
    assert_eq!(draft.brightness, 55);
    assert_eq!(common::speed(&draft), 56);
    assert_eq!(h.state().applied().effect, EffectId::WAVE, "it was applied");
    assert!(has_text(&h, "Applied to the keyboard"));
}

/// The id of the profile the daemon says is on the keyboard, as the window
/// last heard it.
fn status_active(h: &Harness<'_, App>) -> Option<String> {
    match h.state().connection() {
        sidewinder_ui::service::Connection::Online(status) => status.active_profile.clone(),
        other => panic!("the daemon should be online: {other:?}"),
    }
}

#[test]
fn using_a_profile_asks_the_daemon_to_apply_that_profile() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    pick(&mut h, "Focus Wave");
    click_button(&mut h, "Use profile");

    let sent = daemon.backend.recorded();
    assert!(
        sent.iter().any(|call| matches!(
            call,
            Call::ApplyFirmware(s) if s.effect == EffectId::WAVE && s.brightness == 55
        )),
        "the profile's own command reached the keyboard: {sent:?}"
    );
    assert_eq!(common::daemon_profiles(&daemon).1.as_deref(), Some("focus"));
    assert_eq!(status_active(&h).as_deref(), Some("focus"));
}

#[test]
fn only_the_profile_on_the_keyboard_is_active() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    assert!(
        SEED.iter()
            .all(|name| !summary(&h, name).contains("Active")),
        "nothing saved matches the keyboard at first"
    );

    pick(&mut h, "Night Desk");
    click_button(&mut h, "Use profile");
    for name in SEED {
        assert_eq!(
            summary(&h, name).contains("Active"),
            name == "Night Desk",
            "{name}"
        );
    }

    // Changing the draft and applying something else moves the tag away.
    h.state_mut().draft_mut().brightness = 90;
    h.run();
    h.get_by_label("Apply to keyboard").click();
    common::settle(&mut h);
    assert!(
        SEED.iter()
            .all(|name| !summary(&h, name).contains("Active"))
    );
}

#[test]
fn using_a_profile_warns_when_it_would_replace_unapplied_changes() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    let warning = "replaces the changes you have not applied";
    assert!(!has_text(&h, warning), "nothing to lose yet");
    h.state_mut().draft_mut().effect = EffectId::STARLIGHT;
    h.run();
    assert!(has_text(&h, warning));
}

#[test]
fn saving_stores_the_draft_as_a_new_profile_at_the_end_and_selects_it() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    {
        let draft = h.state_mut().draft_mut();
        draft.effect = EffectId::STARLIGHT;
        draft.brightness = 80;
        common::set_primary(draft, Rgb::new(1, 2, 3));
    }
    h.run();
    save_as(&mut h, "  Game night  ");

    let names = rows(&h);
    assert_eq!(names.len(), 5);
    assert_eq!(names.last().map(String::as_str), Some("Game night"));
    assert_eq!(selected(&h), "Game night");
    assert!(summary(&h, "Game night").starts_with("Starlight, 80%"));
    assert!(has_text(&h, "Saved “Game night”."));
    assert_eq!(
        h.get_by_label("New profile name")
            .value()
            .unwrap_or_default(),
        "",
        "the field is ready for the next name"
    );

    // Another client sees it: the daemon holds the profile, not the window.
    let (stored, _) = common::daemon_profiles(&daemon);
    let saved = stored.last().expect("the daemon has profiles");
    assert_eq!(
        (saved.id.as_str(), saved.name.as_str()),
        ("game-night", "Game night")
    );
    assert_eq!(saved.settings.effect, "starlight");
    assert_eq!(saved.settings.brightness, 80);
}

#[test]
fn enter_in_the_name_field_saves() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    type_in(&mut h, "New profile name", "Quick save");
    h.key_press(Key::Enter);
    common::settle(&mut h);
    assert_eq!(rows(&h).last().map(String::as_str), Some("Quick save"));
    assert_eq!(
        common::daemon_names(&daemon).last().map(String::as_str),
        Some("Quick save")
    );
}

#[test]
fn a_profile_cannot_be_saved_without_a_valid_name() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    assert!(
        !has_text(&h, "Give the profile a name."),
        "no scolding up front"
    );

    click_button(&mut h, "Save profile");
    assert!(has_text(&h, "Give the profile a name."));
    assert_eq!(rows(&h).len(), 4);

    // Taken names are caught as they are typed, ignoring case.
    type_in(&mut h, "New profile name", "nIGHT dESK");
    assert!(has_text(&h, "A profile with that name already exists."));
    click_button(&mut h, "Save profile");
    assert_eq!(rows(&h).len(), 4);
    assert!(
        !has_text(&h, "Give the profile a name."),
        "one message at a time"
    );

    h.get_by_label("New profile name").focus();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_label("New profile name")
        .type_text(&"x".repeat(41));
    h.run();
    assert!(has_text(&h, "Use 40 characters or fewer."));
    click_button(&mut h, "Save profile");
    assert_eq!(rows(&h).len(), 4);

    h.get_by_label("New profile name").focus();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_label("New profile name")
        .type_text(&"x".repeat(40));
    h.run();
    assert!(!has_text(&h, "Use 40 characters or fewer."));
    click_button(&mut h, "Save profile");
    assert_eq!(rows(&h).len(), 5, "exactly 40 characters is allowed");
}

#[test]
fn a_saved_profile_can_never_be_dim_or_black() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    {
        let draft = h.state_mut().draft_mut();
        draft.brightness = 5;
        common::set_primary(draft, Rgb::BLACK);
    }
    h.run();
    save_as(&mut h, "Too dark");
    assert!(summary(&h, "Too dark").starts_with(&format!("Static, {MIN_BRIGHTNESS}%")));

    click_button(&mut h, "Use profile");
    let draft = h.state().draft();
    assert_eq!(draft.brightness, MIN_BRIGHTNESS);
    assert_ne!(common::primary(draft), Rgb::BLACK);
}

#[test]
fn arrow_keys_home_and_end_move_the_selection_through_the_list() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    pick(&mut h, "Allie Daily");

    h.key_press(Key::ArrowDown);
    h.run();
    assert_eq!(selected(&h), "Night Desk");
    h.key_press(Key::ArrowDown);
    h.run();
    assert_eq!(selected(&h), "Focus Wave");
    h.key_press(Key::End);
    h.run();
    assert_eq!(selected(&h), "Allie's Rainbow");
    h.key_press(Key::ArrowDown);
    h.run();
    assert_eq!(selected(&h), "Allie's Rainbow", "stops at the end");
    h.key_press(Key::ArrowUp);
    h.run();
    assert_eq!(selected(&h), "Focus Wave");
    h.key_press(Key::Home);
    h.run();
    assert_eq!(selected(&h), "Allie Daily");
}

#[test]
fn rename_accepts_with_enter_and_cancels_with_escape() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    pick(&mut h, "Night Desk");
    click_button(&mut h, "Rename");
    assert!(
        h.query_by_label("Profile name").is_some(),
        "the field is open"
    );

    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_label("Profile name").type_text("Late desk");
    h.run();
    h.key_press(Key::Escape);
    h.run();
    assert!(
        h.query_by_label("Profile name").is_none(),
        "Escape closes it"
    );
    assert_eq!(rows(&h)[1], "Night Desk", "and keeps the old name");

    click_button(&mut h, "Rename");
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_label("Profile name").type_text("Late desk");
    h.run();
    h.key_press(Key::Enter);
    common::settle(&mut h);
    assert!(h.query_by_label("Profile name").is_none());
    assert_eq!(
        rows(&h),
        ["Allie Daily", "Late desk", "Focus Wave", "Allie's Rainbow"]
    );
    assert_eq!(
        common::daemon_names(&daemon),
        rows(&h),
        "the daemon has the new name"
    );
    assert_eq!(selected(&h), "Late desk");
}

#[test]
fn rename_refuses_a_taken_name_but_allows_a_new_capitalisation() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    pick(&mut h, "Night Desk");
    click_button(&mut h, "Rename");
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_label("Profile name").type_text("focus wave");
    h.run();
    assert!(has_text(&h, "A profile with that name already exists."));
    assert!(
        h.get_by_role_and_label(Role::Button, "Save name")
            .accesskit_node()
            .is_disabled()
    );
    h.key_press(Key::Enter);
    h.run();
    assert!(
        h.query_by_label("Profile name").is_some(),
        "Enter does not accept it"
    );
    assert_eq!(rows(&h)[1], "Night Desk");

    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_label("Profile name").type_text("night desk");
    h.run();
    click_button(&mut h, "Save name");
    assert_eq!(rows(&h)[1], "night desk");
}

#[test]
fn choosing_another_profile_closes_an_open_rename() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    click_button(&mut h, "Rename");
    pick(&mut h, "Focus Wave");
    assert!(h.query_by_label("Profile name").is_none());
    assert_eq!(rows(&h), SEED, "nothing was renamed");
}

#[test]
fn duplicate_appends_a_copy_with_a_free_name() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    pick(&mut h, "Night Desk");
    click_button(&mut h, "Duplicate");
    assert_eq!(rows(&h).last().map(String::as_str), Some("Night Desk copy"));
    assert_eq!(selected(&h), "Night Desk copy");
    assert!(summary(&h, "Night Desk copy").starts_with("Breathing, 35%"));

    pick(&mut h, "Night Desk");
    click_button(&mut h, "Duplicate");
    assert_eq!(selected(&h), "Night Desk copy 2");
}

#[test]
fn duplicate_keeps_names_within_the_limit() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    let long = "A".repeat(40);
    save_as(&mut h, &long);
    click_button(&mut h, "Duplicate");
    let copy = selected(&h);
    assert!(copy.chars().count() <= 40, "{copy}");
    assert!(copy.ends_with(" copy"));
}

#[test]
fn deleting_asks_first_and_names_the_profile() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    pick(&mut h, "Night Desk");
    click_button(&mut h, "Delete");
    assert!(
        h.query_by_role_and_label(Role::Button, "Delete “Night Desk”")
            .is_some()
    );
    assert!(h.query_by_role_and_label(Role::Button, "Cancel").is_some());
    assert_eq!(rows(&h).len(), 4, "nothing is deleted yet");

    h.key_press(Key::Escape);
    h.run();
    assert!(
        h.query_by_role_and_label(Role::Button, "Cancel").is_none(),
        "Escape closes the dialog"
    );
    assert_eq!(rows(&h), SEED);

    click_button(&mut h, "Delete");
    click_button(&mut h, "Cancel");
    assert_eq!(rows(&h), SEED, "Cancel keeps it");

    click_button(&mut h, "Delete");
    click_button(&mut h, "Delete “Night Desk”");
    assert_eq!(rows(&h), ["Allie Daily", "Focus Wave", "Allie's Rainbow"]);
    assert_eq!(selected(&h), "Focus Wave", "the next profile is chosen");
    assert_eq!(
        common::daemon_names(&daemon),
        ["Allie Daily", "Focus Wave", "Allie's Rainbow"],
        "the daemon deleted it"
    );
}

#[test]
fn the_last_profile_cannot_be_deleted() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    for _ in 0..3 {
        click_button(&mut h, "Delete");
        let name = selected_name_in_dialog(&h);
        click_button(&mut h, &format!("Delete “{name}”"));
    }
    assert_eq!(rows(&h).len(), 1);
    assert_eq!(common::daemon_names(&daemon).len(), 1);
    let delete = h.get_by_role_and_label(Role::Button, "Delete");
    assert!(delete.accesskit_node().is_disabled());
    delete.click();
    h.run();
    assert!(
        h.query_by_role_and_label(Role::Button, "Cancel").is_none(),
        "no dialog opens"
    );
    assert_eq!(common::daemon_names(&daemon).len(), 1, "the last one stays");
}

/// The name in the open delete dialog's confirm button.
fn selected_name_in_dialog(h: &Harness<'_, App>) -> String {
    h.query_all_by_role(Role::Button)
        .filter_map(|node| node.accesskit_node().label())
        .find_map(|label| {
            label
                .strip_prefix("Delete “")
                .and_then(|rest| rest.strip_suffix('”'))
                .map(str::to_owned)
        })
        .expect("the delete dialog is open")
}

#[test]
fn updating_from_current_settings_can_be_undone() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    {
        let draft = h.state_mut().draft_mut();
        draft.effect = EffectId::WAVE;
        draft.brightness = 90;
    }
    h.run();
    click_button(&mut h, "Update from current settings");
    assert!(summary(&h, "Allie Daily").starts_with("Wave, 90%"));
    assert!(has_text(
        &h,
        "Updated “Allie Daily” from your current settings."
    ));
    assert_eq!(
        common::daemon_profiles(&daemon).0[0].settings.effect,
        "wave"
    );
    assert!(
        h.get_by_role_and_label(Role::Button, "Update from current settings")
            .accesskit_node()
            .is_disabled(),
        "it matches now"
    );

    click_button(&mut h, "Undo");
    assert!(summary(&h, "Allie Daily").starts_with("Static, 72%"));
    assert!(h.query_by_role_and_label(Role::Button, "Undo").is_none());
    let (stored, _) = common::daemon_profiles(&daemon);
    assert_eq!(
        stored[0].settings.effect, "static",
        "the daemon got it back too"
    );
}

#[test]
fn updating_one_profile_leaves_the_others_alone() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    h.state_mut().draft_mut().brightness = 99;
    h.run();
    pick(&mut h, "Focus Wave");
    click_button(&mut h, "Update from current settings");
    assert!(summary(&h, "Focus Wave").contains("99%"));
    assert!(summary(&h, "Night Desk").starts_with("Breathing, 35%"));
}

#[test]
fn a_profile_with_custom_underglow_says_so() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    h.state_mut()
        .document_mut()
        .lightbar
        .custom
        .insert((sidewinder_core::Side::Left, 2), Rgb::new(255, 0, 0));
    h.run();
    save_as(&mut h, "Glow");
    assert!(has_text(&h, "Custom, 1 LED"));

    // A firmware effect runs the whole board, so it carries no custom LEDs.
    h.state_mut().draft_mut().effect = EffectId::WAVE;
    h.run();
    save_as(&mut h, "Waving");
    assert!(!has_text(&h, "Custom, 1 LED"));
}

#[test]
fn the_screen_fits_without_scrolling_at_common_sizes() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    assert_fits(&mut h, "seed profiles");

    for name in SEED {
        pick(&mut h, name);
        assert_fits(&mut h, name);
    }

    // Two colours and a speed make the tallest facts.
    h.state_mut().draft_mut().effect = EffectId::STARLIGHT;
    h.run();
    save_as(&mut h, "Starry");
    assert_fits(&mut h, "Starlight profile");
}

#[test]
fn the_page_does_not_scroll_when_the_list_is_long() {
    let daemon = common::TestDaemon::start();
    let mut h = open_at(&daemon, Vec2::new(1280.0, 720.0));
    for n in 1..=8 {
        save_as(&mut h, &format!("Extra {n}"));
    }
    assert_eq!(rows(&h).len(), 12);
    assert!(!h.state().overflows(), "the list scrolls, not the page");

    // Keyboard selection scrolls the list to show the row it reaches.
    h.get_by_role_and_label(Role::RadioButton, "Extra 8")
        .focus();
    h.run();
    let in_view = |h: &Harness<'_, App>, name: &str| {
        let rect = h.get_by_role_and_label(Role::RadioButton, name).rect();
        rect.top() >= 49.0 && rect.bottom() <= 720.0 - 54.0
    };
    assert!(in_view(&h, "Extra 8"));
    assert!(
        !in_view(&h, "Allie Daily"),
        "the first row is scrolled away"
    );

    h.key_press(Key::Home);
    h.run();
    h.run_steps(30);
    assert_eq!(selected(&h), "Allie Daily");
    assert!(in_view(&h, "Allie Daily"));
    h.key_press(Key::End);
    h.run();
    h.run_steps(30);
    assert_eq!(selected(&h), "Extra 8");
    assert!(in_view(&h, "Extra 8"));

    assert_fits(&mut h, "twelve profiles");
}

#[test]
fn error_messages_and_dialogs_do_not_push_the_page_into_scrolling() {
    let daemon = common::TestDaemon::start();
    let mut h = open_profiles(&daemon);
    for n in 1..=4 {
        save_as(&mut h, &format!("Extra {n}"));
    }
    click_button(&mut h, "Save profile");
    assert!(has_text(&h, "Give the profile a name."));
    assert_fits(&mut h, "empty name error");

    type_in(&mut h, "New profile name", "night desk");
    assert!(has_text(&h, "A profile with that name already exists."));
    assert_fits(&mut h, "duplicate name error");

    click_button(&mut h, "Rename");
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_label("Profile name").type_text("");
    h.key_press(Key::Backspace);
    h.run();
    assert!(has_text(&h, "Give the profile a name."));
    assert_fits(&mut h, "rename error");
}

#[test]
fn a_narrow_window_still_shows_every_part_and_reports_the_scroll() {
    let daemon = common::TestDaemon::start();
    let h = open_at(&daemon, Vec2::new(629.0, 691.0));
    assert!(h.state().overflows(), "the stacked layout scrolls");
    assert!(
        h.query_by_role_and_label(Role::Button, "Use profile")
            .is_some()
    );
    assert_eq!(rows(&h), SEED);
}

#[test]
fn a_refusal_from_the_daemon_is_shown_and_the_list_matches_the_daemon() {
    let daemon = common::TestDaemon::start_with(sidewinderd::Persistence::Locked(
        "unreadable on purpose".to_owned(),
    ));
    let mut h = open_profiles(&daemon);
    save_as(&mut h, "Refused");
    assert!(
        has_text(&h, "left untouched"),
        "the daemon's own sentence is shown"
    );
    assert_eq!(rows(&h), SEED, "the refused profile is not listed");
    assert_eq!(common::daemon_names(&daemon), SEED);

    pick(&mut h, "Night Desk");
    click_button(&mut h, "Delete");
    click_button(&mut h, "Delete “Night Desk”");
    assert!(has_text(&h, "left untouched"));
    assert_eq!(rows(&h), SEED, "a refused delete keeps the row");
    assert_eq!(selected(&h), "Night Desk");
    assert_eq!(common::daemon_names(&daemon), SEED);
}

#[test]
fn without_the_service_the_screen_explains_instead_of_listing() {
    let mut h = common::harness_with(
        Vec2::new(1280.0, 800.0),
        ThemeInput::FALLBACK_DARK,
        AccentChoice::Theme,
    );
    h.state_mut().open(Screen::Profiles);
    common::settle(&mut h);
    assert!(rows(&h).is_empty(), "no list");
    assert!(
        h.query_by_role_and_label(Role::Button, "Save profile")
            .is_none(),
        "nothing can be saved"
    );
    assert!(has_text(&h, "The keyboard service is not running"));
    assert!(has_text(&h, "systemctl --user start sidewinderd"));
    assert_fits(&mut h, "offline profiles");
}
