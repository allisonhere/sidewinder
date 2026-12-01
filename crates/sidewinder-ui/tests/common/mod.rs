// SPDX-License-Identifier: GPL-2.0-or-later
//! Helpers shared by the integration tests: a ready-made app harness, two
//! real Omarchy themes and the screen sizes the app must fit without scrolling.
#![allow(dead_code, missing_docs)]

use egui::Vec2;
use egui_kittest::Harness;
use sidewinder_core::Rgb;
use sidewinder_engine::{EffectId, Settings, Value};
use sidewinder_ui::App;
use sidewinder_ui::theme::{AccentChoice, Appearance, ThemeInput, ThemeSource};

/// Common desktop sizes the screens must fit at without a scrollbar.
pub const FIT_SIZES: [(f32, f32); 7] = [
    (1264.0, 691.0),
    (1280.0, 720.0),
    (1366.0, 768.0),
    (1280.0, 800.0),
    (1440.0, 900.0),
    (1280.0, 1024.0),
    (1920.0, 1080.0),
];

/// The Omarchy "Azure Glow" theme (dark).
pub fn azure_glow() -> ThemeInput {
    ThemeInput {
        background: "#0a0f1a".parse().unwrap(),
        foreground: "#a8dfff".parse().unwrap(),
        accent: "#00aaff".parse().unwrap(),
        dark: true,
    }
}

/// The Catppuccin Latte theme (light).
pub fn latte() -> ThemeInput {
    ThemeInput {
        background: "#eff1f5".parse().unwrap(),
        foreground: "#4c4f69".parse().unwrap(),
        accent: "#1e66f5".parse().unwrap(),
        dark: false,
    }
}

/// An app in a window of `size`, following `theme` through the Omarchy source.
pub fn harness_with(size: Vec2, theme: ThemeInput, accent: AccentChoice) -> Harness<'static, App> {
    let appearance = Appearance {
        source: ThemeSource::Omarchy,
        accent,
        ..Appearance::default()
    };
    let mut harness = Harness::builder()
        .with_size(size)
        .with_theme(if theme.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        })
        .build_eframe(move |cc| App::with_appearance(&cc.egui_ctx, appearance, Some(theme)));
    harness.run();
    harness
}

/// The default test app: dark, 1180x760.
pub fn harness() -> Harness<'static, App> {
    harness_with(
        Vec2::new(1180.0, 760.0),
        ThemeInput::FALLBACK_DARK,
        AccentChoice::Theme,
    )
}

/// Write the current frame to `$SIDEWINDER_REVIEW_DIR/<name>.png` (default
/// `/tmp/sidewinder-review`) for design review. Needs a graphics adapter.
pub fn save_png(harness: &mut Harness<'_, App>, name: &str) {
    let dir =
        std::env::var("SIDEWINDER_REVIEW_DIR").unwrap_or_else(|_| "/tmp/sidewinder-review".into());
    std::fs::create_dir_all(&dir).unwrap();
    let path = format!("{dir}/{name}.png");
    harness
        .render()
        .expect("needs a graphics adapter")
        .save(&path)
        .unwrap();
    println!("{path}");
}

/// The shared `colour` parameter (the colour of Static, the base of Custom keys).
pub fn primary(settings: &Settings) -> Rgb {
    let spec = EffectId::STATIC.effect().params()[0];
    match settings.params.value(&spec) {
        Value::Colour(colour) => colour,
        other => panic!("colour is not a colour: {other:?}"),
    }
}

/// Set the shared `colour` parameter.
pub fn set_primary(settings: &mut Settings, colour: Rgb) {
    settings.params.set("colour", Value::Colour(colour));
}

/// The `speed` parameter of effects that have one.
pub fn speed(settings: &Settings) -> i32 {
    let spec = *EffectId::WAVE
        .effect()
        .params()
        .iter()
        .find(|spec| spec.id == "speed")
        .unwrap();
    match settings.params.value(&spec) {
        Value::Int(n) => n,
        other => panic!("speed is not a number: {other:?}"),
    }
}
