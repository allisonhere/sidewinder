// SPDX-License-Identifier: GPL-2.0-or-later
//! Renders the app to PNG files for design review:
//! `cargo test -p sidewinder-ui --test render -- --ignored --nocapture`.
//! Needs a graphics adapter. Files go to `$SIDEWINDER_REVIEW_DIR` or
//! `/tmp/sidewinder-review`.
#![allow(missing_docs)]

use egui_kittest::Harness;
use sidewinder_ui::App;
use sidewinder_ui::theme::{AccentChoice, Appearance, ThemeInput, ThemeSource};

fn azure_glow() -> ThemeInput {
    ThemeInput {
        background: "#0a0f1a".parse().unwrap(),
        foreground: "#a8dfff".parse().unwrap(),
        accent: "#00aaff".parse().unwrap(),
        dark: true,
    }
}

fn latte() -> ThemeInput {
    ThemeInput {
        background: "#eff1f5".parse().unwrap(),
        foreground: "#4c4f69".parse().unwrap(),
        accent: "#1e66f5".parse().unwrap(),
        dark: false,
    }
}

fn render(
    name: &str,
    theme: ThemeInput,
    accent: AccentChoice,
    size: egui::Vec2,
    zoom: f32,
    setup: impl FnOnce(&mut App),
    interact: impl FnOnce(&mut Harness<'_, App>),
) {
    let appearance = Appearance {
        source: ThemeSource::Omarchy,
        accent,
        ..Appearance::default()
    };
    let mut setup = Some(setup);
    let mut harness = Harness::builder()
        .with_size(size)
        .with_theme(if theme.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        })
        .build_eframe(|cc| {
            let mut app = App::with_appearance(
                &cc.egui_ctx,
                appearance,
                Some(theme),
                std::path::PathBuf::from("/nonexistent/sidewinder.sock"),
            );
            if let Some(setup) = setup.take() {
                setup(&mut app);
            }
            app
        });
    harness.ctx.set_zoom_factor(zoom);
    harness.run();
    interact(&mut harness);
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

#[test]
#[ignore = "renders PNGs for review and needs a graphics adapter"]
fn render_for_review() {
    use egui_kittest::kittest::Queryable;
    use sidewinder_engine::EffectId;

    let wide = egui::vec2(1180.0, 760.0);
    let min = egui::vec2(960.0, 640.0);
    // What a tiling window manager actually handed the app on this machine.
    let tiled = egui::vec2(629.0, 691.0);
    let theme = AccentChoice::Theme;
    render("dark-wide", azure_glow(), theme, wide, 1.0, |_| {}, |_| {});
    render("light-wide", latte(), theme, wide, 1.0, |_| {}, |_| {});
    render("dark-min", azure_glow(), theme, min, 1.0, |_| {}, |_| {});
    render("light-min", latte(), theme, min, 1.0, |_| {}, |_| {});
    render(
        "dark-tiled",
        azure_glow(),
        theme,
        tiled,
        1.0,
        |_| {},
        |_| {},
    );
    render(
        "dark-zoom150",
        azure_glow(),
        theme,
        wide,
        1.5,
        |_| {},
        |_| {},
    );
    render(
        "dark-wave",
        azure_glow(),
        theme,
        wide,
        1.0,
        |app| app.draft_mut().effect = EffectId::WAVE,
        |_| {},
    );
    render(
        "dark-appearance",
        azure_glow(),
        theme,
        wide,
        1.0,
        |_| {},
        |harness| {
            harness.get_by_label("Appearance").click();
            harness.run();
        },
    );
    render(
        "dark-focus",
        azure_glow(),
        theme,
        wide,
        1.0,
        |_| {},
        |harness| {
            harness
                .get_by_role_and_label(egui::accesskit::Role::Slider, "Brightness")
                .focus();
            harness.run();
        },
    );
    render(
        "dark-hover",
        azure_glow(),
        theme,
        wide,
        1.0,
        |_| {},
        |harness| {
            let rect = harness
                .get_by_role_and_label(egui::accesskit::Role::RadioButton, "Breathing")
                .rect();
            harness.hover_at(rect.center());
            harness.run();
        },
    );
    render(
        "light-yellow",
        latte(),
        AccentChoice::Custom("#ffd166".parse().unwrap()),
        wide,
        1.0,
        |app| app.draft_mut().effect = EffectId::WAVE,
        |_| {},
    );
    render(
        "dark-720-starlight",
        azure_glow(),
        theme,
        egui::vec2(1280.0, 720.0),
        1.0,
        |app| app.draft_mut().effect = EffectId::STARLIGHT,
        |_| {},
    );
    render(
        "dark-1024",
        azure_glow(),
        theme,
        egui::vec2(1280.0, 1024.0),
        1.0,
        |_| {},
        |_| {},
    );
    render(
        "dark-1024-starlight",
        azure_glow(),
        theme,
        egui::vec2(1280.0, 1024.0),
        1.0,
        |app| app.draft_mut().effect = EffectId::STARLIGHT,
        |_| {},
    );
    render(
        "light-1080",
        latte(),
        theme,
        egui::vec2(1920.0, 1080.0),
        1.0,
        |app| app.draft_mut().effect = EffectId::WAVE,
        |_| {},
    );
    render(
        "dark-691",
        azure_glow(),
        theme,
        egui::vec2(1264.0, 691.0),
        1.0,
        |_| {},
        |_| {},
    );
    render(
        "dark-rainbow",
        azure_glow(),
        theme,
        wide,
        1.0,
        |app| app.draft_mut().effect = EffectId::VERTICAL_RAINBOW,
        |_| {},
    );
}
