// SPDX-License-Identifier: GPL-2.0-or-later
//! Renders the Profiles screen to PNG files for design review:
//! `cargo test -p sidewinder-ui --test profiles_render -- --ignored --nocapture`.
//! Needs a graphics adapter. Files go to `$SIDEWINDER_REVIEW_DIR` or
//! `/tmp/sidewinder-review`.
#![allow(missing_docs)]

mod common;

use egui::Vec2;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sidewinder_engine::EffectId;
use sidewinder_ui::theme::{AccentChoice, ThemeInput};
use sidewinder_ui::{App, Screen};

/// A fresh daemon and a window on it; keep the daemon alive while drawing.
fn open(size: Vec2, theme: ThemeInput) -> (common::TestDaemon, Harness<'static, App>) {
    let daemon = common::TestDaemon::start();
    let mut h = common::harness_online_themed(&daemon, size, theme, AccentChoice::Theme);
    h.state_mut().open(Screen::Profiles);
    common::settle(&mut h);
    (daemon, h)
}

fn save_as(h: &mut Harness<'_, App>, name: &str) {
    h.get_by_label("New profile name").focus();
    h.run();
    h.get_by_label("New profile name").type_text(name);
    h.run();
    h.get_by_label("Save profile").click();
    common::settle(h);
}

fn pick(h: &mut Harness<'_, App>, name: &str) {
    h.get_by_role_and_label(Role::RadioButton, name).click();
    h.run();
}

fn shoot(h: &mut Harness<'_, App>, name: &str) {
    h.run();
    common::save_png(h, &format!("profiles-{name}"));
}

#[test]
#[ignore = "renders PNGs for review and needs a graphics adapter"]
fn render_profiles_for_review() {
    let themes = [("dark", common::azure_glow()), ("light", common::latte())];
    for (tone, theme) in themes {
        for (w, h_) in [(1280.0, 720.0), (1280.0, 1024.0)] {
            let (_daemon, mut h) = open(Vec2::new(w, h_), theme);
            shoot(&mut h, &format!("{tone}-{w}x{h_}"));
        }
    }

    let theme = common::azure_glow();
    let size = Vec2::new(1280.0, 720.0);

    // A second profile chosen, and the keyboard focus on its row.
    let (_daemon, mut h) = open(size, theme);
    pick(&mut h, "Focus Wave");
    shoot(&mut h, "dark-selected-wave");

    // The active profile carries its tag.
    let (_daemon, mut h) = open(size, theme);
    pick(&mut h, "Allie Daily");
    h.run();
    h.get_by_role_and_label(Role::Button, "Use profile").click();
    common::settle(&mut h);
    shoot(&mut h, "dark-active");

    // Eight profiles: the list scrolls inside its card.
    let (_daemon, mut h) = open(size, theme);
    for name in ["Gaming", "Movie night", "Work", "Party"] {
        save_as(&mut h, name);
    }
    shoot(&mut h, "dark-eight");
    let (_daemon, mut h) = open(size, common::latte());
    for name in ["Gaming", "Movie night", "Work", "Party"] {
        save_as(&mut h, name);
    }
    shoot(&mut h, "light-eight");

    // Save with an empty name, and with a taken one.
    let (_daemon, mut h) = open(size, theme);
    h.get_by_label("Save profile").click();
    common::settle(&mut h);
    shoot(&mut h, "dark-empty-name");
    h.get_by_label("New profile name").focus();
    h.run();
    h.get_by_label("New profile name").type_text("night desk");
    h.run();
    shoot(&mut h, "dark-duplicate-name");

    // Renaming, with an error.
    let (_daemon, mut h) = open(size, theme);
    h.get_by_role_and_label(Role::Button, "Rename").click();
    h.run();
    shoot(&mut h, "dark-rename");
    h.get_by_label("Profile name").focus();
    h.run();
    h.get_by_label("Profile name")
        .type_text(" copy that is far too long to be a good name");
    h.run();
    shoot(&mut h, "dark-rename-error");

    // The delete dialog, in both themes.
    for (tone, theme) in themes {
        let (_daemon, mut h) = open(size, theme);
        pick(&mut h, "Night Desk");
        h.run();
        h.get_by_role_and_label(Role::Button, "Delete").click();
        h.run();
        shoot(&mut h, &format!("{tone}-delete"));
    }

    // Update from the draft, with the undo in the title row.
    let (_daemon, mut h) = open(size, theme);
    h.state_mut().draft_mut().effect = EffectId::WAVE;
    h.state_mut().draft_mut().brightness = 90;
    h.run();
    h.get_by_label("Update from current settings").click();
    common::settle(&mut h);
    shoot(&mut h, "dark-updated");

    // Narrow, as a tiling window manager may hand out.
    let (_daemon, mut h) = open(Vec2::new(629.0, 691.0), theme);
    shoot(&mut h, "dark-tiled");
    let (_daemon, mut h) = open(Vec2::new(960.0, 640.0), common::latte());
    shoot(&mut h, "light-960x640");
}
