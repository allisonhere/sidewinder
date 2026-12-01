// SPDX-License-Identifier: GPL-2.0-or-later
//! Writes PNGs of the Device screen for design review.
#![allow(missing_docs)]

mod common;

use egui::Vec2;
use egui_kittest::kittest::Queryable;
use sidewinder_ui::Screen;
use sidewinder_ui::theme::AccentChoice;

#[test]
#[ignore = "renders PNGs for review and needs a graphics adapter"]
fn render_device_for_review() {
    let themes = [("dark", common::azure_glow()), ("light", common::latte())];
    for (name, theme) in themes {
        for (w, h) in [(1280.0, 720.0), (1280.0, 1024.0), (629.0, 691.0)] {
            let mut harness = common::harness_with(Vec2::new(w, h), theme, AccentChoice::Theme);
            harness.state_mut().open(Screen::Device);
            harness.run();
            common::save_png(&mut harness, &format!("device-{name}-{w}x{h}"));
        }
        let mut harness =
            common::harness_with(Vec2::new(1280.0, 720.0), theme, AccentChoice::Theme);
        harness.state_mut().open(Screen::Device);
        harness.run();
        harness.get_by_label("Copy details").click();
        harness.run();
        common::save_png(&mut harness, &format!("device-{name}-copied"));
    }
}
