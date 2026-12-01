// SPDX-License-Identifier: GPL-2.0-or-later
//! Maps a [`Palette`] and the design tokens onto egui's `Visuals`, `Style`
//! and fonts.

use std::sync::Arc;

use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke,
    TextStyle, Theme, Vec2, Visuals,
    style::{Selection, WidgetVisuals, Widgets},
};
use sidewinder_core::Rgb;

use super::oklab::mix;
use super::palette::{Palette, ThemeInput};
use super::tokens::{radius, size, space};

/// Name of the semibold font family, for headings, buttons and emphasis.
pub const SEMIBOLD: &str = "Inter SemiBold";

/// An [`Rgb`] as an egui colour.
#[must_use]
pub fn color(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb.r, rgb.g, rgb.b)
}

/// The semibold font at a size.
#[must_use]
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

/// Register Inter (Regular and SemiBold) once, at startup.
pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "Inter".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        SEMIBOLD.to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/Inter-SemiBold.ttf"
        ))),
    );
    // Keep egui's default fonts behind Inter as fallbacks for symbols and emoji.
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "Inter".to_owned());
    let mut semibold_chain = vec![SEMIBOLD.to_owned()];
    semibold_chain.extend(
        proportional
            .iter()
            .filter(|name| name.as_str() != "Inter")
            .cloned(),
    );
    fonts
        .families
        .insert(FontFamily::Name(SEMIBOLD.into()), semibold_chain);
    ctx.set_fonts(fonts);
}

fn widget(fill: Rgb, stroke: Rgb, ink: Rgb) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill: color(fill),
        weak_bg_fill: color(fill),
        bg_stroke: Stroke::new(1.0, color(stroke)),
        corner_radius: CornerRadius::same(radius::CONTROL),
        fg_stroke: Stroke::new(1.0, color(ink)),
        expansion: 0.0,
    }
}

fn visuals(p: &Palette) -> Visuals {
    let mut v = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = color(p.bg);
    v.window_fill = color(p.raised);
    v.window_stroke = Stroke::new(1.0, color(p.border));
    v.window_corner_radius = CornerRadius::same(radius::CARD);
    v.menu_corner_radius = CornerRadius::same(radius::CONTROL + 2);
    v.extreme_bg_color = color(if p.dark { p.bg } else { p.surface });
    v.faint_bg_color = color(p.surface);
    v.code_bg_color = color(p.surface);
    v.hyperlink_color = color(p.accent_fg);
    v.warn_fg_color = color(p.warning);
    v.error_fg_color = color(p.error);
    v.override_text_color = None;
    v.slider_trailing_fill = true;
    v.selection = Selection {
        bg_fill: color(mix(p.raised, p.accent, 0.38)),
        stroke: Stroke::new(1.5, color(p.focus)),
    };
    v.widgets = Widgets {
        noninteractive: WidgetVisuals {
            bg_fill: color(p.surface),
            weak_bg_fill: color(p.surface),
            bg_stroke: Stroke::new(1.0, color(p.border)),
            corner_radius: CornerRadius::same(radius::CONTROL),
            fg_stroke: Stroke::new(1.0, color(p.text)),
            expansion: 0.0,
        },
        // Controls need a 3:1 outline (WCAG 1.4.11): radios, inputs and buttons.
        inactive: widget(p.hover, p.border_strong, p.text),
        hovered: widget(p.pressed, p.text_muted, p.text),
        active: widget(p.pressed, p.accent_fg, p.text),
        open: widget(p.pressed, p.text_muted, p.text),
    };
    v
}

fn text_styles() -> std::collections::BTreeMap<TextStyle, FontId> {
    let regular = |s: f32| FontId::new(s, FontFamily::Proportional);
    [
        (TextStyle::Small, regular(size::CAPTION)),
        (TextStyle::Body, regular(size::BODY)),
        (TextStyle::Button, semibold(size::BODY)),
        (TextStyle::Heading, semibold(size::TITLE)),
        (
            TextStyle::Monospace,
            FontId::new(size::BODY - 1.0, FontFamily::Monospace),
        ),
        (TextStyle::Name("Subtitle".into()), semibold(size::SUBTITLE)),
    ]
    .into_iter()
    .collect()
}

/// The text style for section headings.
#[must_use]
pub fn subtitle() -> TextStyle {
    TextStyle::Name("Subtitle".into())
}

fn palette_id() -> egui::Id {
    egui::Id::new("sidewinder-palette")
}

/// The palette last passed to [`apply`]. Widgets read it from here instead of
/// threading it through every call.
#[must_use]
pub fn palette(ctx: &Context) -> Palette {
    ctx.data(|data| data.get_temp::<Palette>(palette_id()))
        .unwrap_or_else(|| Palette::generate(ThemeInput::FALLBACK_DARK))
}

/// Apply the palette and tokens. Cheap enough to call when the palette changes.
pub fn apply(ctx: &Context, palette: &Palette) {
    ctx.data_mut(|data| data.insert_temp(palette_id(), *palette));
    let theme = if palette.dark {
        Theme::Dark
    } else {
        Theme::Light
    };
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, visuals(palette));
    ctx.all_styles_mut(|style| {
        style.text_styles = text_styles();
        style.spacing.item_spacing = Vec2::splat(space::SM);
        style.spacing.button_padding = Vec2::new(space::MD, space::XS + 2.0);
        style.spacing.interact_size = Vec2::new(40.0, 32.0);
        style.spacing.window_margin = Margin::same(space::LG as i8);
        style.spacing.menu_margin = Margin::same(space::SM as i8);
        style.spacing.indent = space::LG;
        style.animation_time = 0.12;
    });
}
