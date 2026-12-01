// SPDX-License-Identifier: GPL-2.0-or-later
//! Renders the Lightbar screen to PNG files for design review:
//! `cargo test -p sidewinder-ui --test lightbar_render -- --ignored --nocapture`.
//! Needs a graphics adapter. Files go to `$SIDEWINDER_REVIEW_DIR` or
//! `/tmp/sidewinder-review`.
#![allow(missing_docs)]

mod common;

use egui::accesskit::Role;
use egui::{Key, Modifiers, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sidewinder_core::{Rgb, Side};
use sidewinder_engine::EffectId;
use sidewinder_ui::model::COLOUR_PRESETS;
use sidewinder_ui::theme::{AccentChoice, ThemeInput};
use sidewinder_ui::{App, Screen};

fn open(size: Vec2, theme: ThemeInput) -> Harness<'static, App> {
    let mut h = common::harness_with(size, theme, AccentChoice::Theme);
    h.state_mut().open(Screen::Lightbar);
    {
        let custom = &mut h.state_mut().document_mut().lightbar.custom;
        for index in 0..4 {
            custom.insert((Side::Left, index), COLOUR_PRESETS[2]);
        }
        custom.insert((Side::Left, 4), COLOUR_PRESETS[3]);
        custom.insert((Side::Right, 7), Rgb::new(0x12, 0x34, 0x56));
        custom.insert((Side::Right, 8), COLOUR_PRESETS[4]);
    }
    h.run();
    h
}

fn select(h: &mut Harness<'_, App>, names: &[&str]) {
    for name in names {
        h.get_by_role_and_label(Role::CheckBox, name).click();
        h.run();
    }
}

#[test]
#[ignore = "renders PNGs for review and needs a graphics adapter"]
fn render_for_review() {
    let themes = [("dark", common::azure_glow()), ("light", common::latte())];
    for (name, theme) in themes {
        for (w, h_) in [(1280.0, 720.0), (1280.0, 1024.0)] {
            let mut h = open(Vec2::new(w, h_), theme);
            common::save_png(&mut h, &format!("lightbar-{name}-{w}x{h_}-empty"));
            select(&mut h, &["Left LED 2", "Left LED 3", "Right LED 8"]);
            common::save_png(&mut h, &format!("lightbar-{name}-{w}x{h_}-selected"));
        }

        let mut h = open(Vec2::new(1280.0, 720.0), theme);
        h.state_mut().draft_mut().effect = EffectId::WAVE;
        h.run();
        select(&mut h, &["Left LED 1", "Left LED 2"]);
        common::save_png(&mut h, &format!("lightbar-{name}-notice"));

        let mut h = open(Vec2::new(1280.0, 720.0), theme);
        select(&mut h, &["Right LED 3"]);
        h.get_by_role(Role::TextInput).focus();
        h.run();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.run();
        h.get_by_role(Role::TextInput).type_text("#000000");
        h.run();
        common::save_png(&mut h, &format!("lightbar-{name}-black"));

        let mut h = open(Vec2::new(1280.0, 720.0), theme);
        h.get_by_label("Right side").click();
        h.run();
        h.get_by_role_and_label(Role::CheckBox, "Right LED 1")
            .focus();
        h.run();
        h.key_press(Key::ArrowRight);
        h.run();
        h.get_by_label("Mirror to the other side").click();
        h.run();
        common::save_png(&mut h, &format!("lightbar-{name}-focus-mirror"));

        let mut h = open(Vec2::new(629.0, 691.0), theme);
        select(&mut h, &["Left LED 2"]);
        common::save_png(&mut h, &format!("lightbar-{name}-tiled"));
    }
}
