// SPDX-License-Identifier: GPL-2.0-or-later
//! Renders the Matrix screen to PNG for design review:
//! `cargo test -p sidewinder-ui --test matrix_render -- --ignored --nocapture`.
#![allow(missing_docs)]

mod common;

use egui::{Key, Vec2};
use egui_kittest::kittest::Queryable;
use sidewinder_ui::Screen;
use sidewinder_ui::model::EffectId;
use sidewinder_ui::theme::AccentChoice;

use common::{azure_glow, harness_with, latte, save_png};

#[test]
#[ignore = "renders PNGs for review and needs a graphics adapter"]
fn render_matrix_for_review() {
    for (theme_name, theme) in [("dark", azure_glow()), ("light", latte())] {
        for (w, h_px) in [(1280.0, 720.0), (1280.0, 1024.0)] {
            let mut h = harness_with(Vec2::new(w, h_px), theme, AccentChoice::Theme);
            h.state_mut().open(Screen::Matrix);
            h.state_mut().draft_mut().effect = EffectId::Direct;
            h.run();
            // Paint a few keys so the editor shows real work.
            h.get_by_label_contains("Keyboard editor").focus();
            h.run();
            for _ in 0..6 {
                h.key_press(Key::Space);
                h.run();
                h.key_press(Key::ArrowRight);
                h.run();
            }
            save_png(&mut h, &format!("matrix-{theme_name}-{w}x{h_px}"));
        }
    }
    let mut h = harness_with(Vec2::new(1280.0, 720.0), azure_glow(), AccentChoice::Theme);
    h.state_mut().open(Screen::Matrix);
    h.run();
    save_png(&mut h, "matrix-dark-notice");
}
