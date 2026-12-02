// SPDX-License-Identifier: GPL-2.0-or-later
//! Sidewinder, a lighting control app.

use std::sync::Arc;

use sidewinder_ui::App;
use sidewinder_ui::theme::tokens::MIN_WINDOW;

/// The window icon; the same picture the desktop entry installs.
const ICON_PNG: &[u8] = include_bytes!("../../../packaging/icons/256x256/sidewinder.png");

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(ICON_PNG).expect("the embedded icon is a PNG");
    let viewport = egui::ViewportBuilder::default()
        .with_title("Sidewinder")
        .with_app_id("sidewinder")
        .with_icon(Arc::new(icon))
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
