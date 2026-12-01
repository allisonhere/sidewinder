// SPDX-License-Identifier: GPL-2.0-or-later
//! Sidewinder, a lighting control app.

use sidewinder_ui::App;
use sidewinder_ui::theme::tokens::MIN_WINDOW;

fn main() -> eframe::Result {
    let viewport = egui::ViewportBuilder::default()
        .with_title("Sidewinder")
        .with_app_id("sidewinder")
        .with_inner_size([1280.0, 1024.0])
        .with_min_inner_size(MIN_WINDOW);
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Sidewinder",
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}
