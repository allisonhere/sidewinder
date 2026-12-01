// SPDX-License-Identifier: GPL-2.0-or-later
//! Generates every UI colour from three inputs: background, foreground and
//! accent. Surfaces step in lightness in OKLCH; text, accent and status
//! colours are then nudged until they meet WCAG contrast targets, so any
//! Omarchy theme or custom accent yields a readable result.

use sidewinder_core::Rgb;

use super::oklab::{Oklch, contrast, ensure_contrast, mix};

/// Text on every surface: AA for body text is 4.5; we aim higher.
pub const TEXT_CONTRAST: f32 = 7.0;
/// Secondary text. WCAG AA for normal text.
pub const MUTED_CONTRAST: f32 = 4.5;
/// Controls and focus indicators. WCAG 1.4.11 non-text contrast.
pub const COMPONENT_CONTRAST: f32 = 3.0;

/// The raw colours a theme provides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeInput {
    /// Window background.
    pub background: Rgb,
    /// Main text colour.
    pub foreground: Rgb,
    /// Brand/selection colour.
    pub accent: Rgb,
    /// True for a dark theme.
    pub dark: bool,
}

impl ThemeInput {
    /// The built-in dark theme, used when no Omarchy theme is available.
    pub const FALLBACK_DARK: Self = Self {
        background: Rgb::new(0x11, 0x13, 0x18),
        foreground: Rgb::new(0xe6, 0xe9, 0xef),
        accent: Rgb::new(0x00, 0xaa, 0xff),
        dark: true,
    };

    /// The built-in light theme, for Manual mode.
    pub const FALLBACK_LIGHT: Self = Self {
        background: Rgb::new(0xf1, 0xf3, 0xf6),
        foreground: Rgb::new(0x1a, 0x1d, 0x24),
        accent: Rgb::new(0x00, 0x7a, 0xcc),
        dark: false,
    };
}

/// Every colour the UI uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// True for a dark palette.
    pub dark: bool,
    /// Window canvas.
    pub bg: Rgb,
    /// Panels: navigation rail and bars.
    pub surface: Rgb,
    /// Cards and inputs.
    pub raised: Rgb,
    /// A control under the pointer.
    pub hover: Rgb,
    /// A control being pressed.
    pub pressed: Rgb,
    /// Quiet dividers and card outlines.
    pub border: Rgb,
    /// Outlines that must be seen (inputs, sliders): at least 3:1.
    pub border_strong: Rgb,
    /// Body text.
    pub text: Rgb,
    /// Secondary text.
    pub text_muted: Rgb,
    /// Disabled text. Exempt from contrast rules.
    pub text_disabled: Rgb,
    /// Accent for fills, icons and indicators.
    pub accent: Rgb,
    /// Accent while hovered.
    pub accent_hover: Rgb,
    /// Accent while pressed.
    pub accent_active: Rgb,
    /// Faint accent wash for selected rows and cards.
    pub accent_subtle: Rgb,
    /// Text on an accent fill.
    pub on_accent: Rgb,
    /// The accent as a mark on a surface: indicators, links, slider fills.
    /// At least 3:1 on every surface.
    pub accent_fg: Rgb,
    /// Keyboard focus ring.
    pub focus: Rgb,
    /// Positive status text.
    pub success: Rgb,
    /// Caution status text.
    pub warning: Rgb,
    /// Error status text.
    pub error: Rgb,
}

impl Palette {
    /// Derive the full palette.
    #[must_use]
    pub fn generate(input: ThemeInput) -> Self {
        let dark = input.dark;
        let base = Oklch::from_rgb(input.background);
        let tint_chroma = base.c.min(0.035);
        let tint = |l: f32| {
            Oklch {
                l,
                c: tint_chroma,
                h: base.h,
            }
            .to_rgb()
        };

        let (bg, surface, raised, hover, pressed, border, strong) = if dark {
            let l = base.l.clamp(0.14, 0.24);
            (
                tint(l),
                tint(l + 0.025),
                tint(l + 0.055),
                tint(l + 0.09),
                tint(l + 0.12),
                tint(l + 0.15),
                tint(l + 0.36),
            )
        } else {
            let l = base.l.clamp(0.90, 0.975);
            (
                tint(l),
                tint(l + (1.0 - l) * 0.55),
                Rgb::WHITE,
                tint(0.95),
                tint(0.92),
                tint(0.88),
                tint(0.60),
            )
        };
        let surfaces = [bg, surface, raised, hover, pressed];
        let border_strong = ensure_contrast(strong, &[bg, surface, raised], COMPONENT_CONTRAST);

        let seed_text = {
            let c = Oklch::from_rgb(input.foreground);
            let right_side = (c.l > 0.5) == dark;
            if right_side {
                c.with_c(c.c.min(0.05)).to_rgb()
            } else if dark {
                Rgb::new(0xe6, 0xe9, 0xef)
            } else {
                Rgb::new(0x1a, 0x1d, 0x24)
            }
        };
        let text = ensure_contrast(seed_text, &surfaces, TEXT_CONTRAST);
        let text_muted = ensure_contrast(mix(text, surface, 0.38), &surfaces, MUTED_CONTRAST);
        let text_disabled = mix(text, surface, 0.62);

        // `accent` is a fill that carries `on_accent` text; `accent_fg` is the
        // same hue as a mark on a surface (indicators, links, focus). They have
        // different contrast jobs, so a pale accent can stay a pale fill.
        let (hover_dl, active_dl) = if dark { (0.04, -0.05) } else { (-0.04, -0.08) };
        let variants = |a: Oklch| {
            [
                a.to_rgb(),
                a.with_l(a.l + hover_dl).to_rgb(),
                a.with_l(a.l + active_dl).to_rgb(),
            ]
        };
        let worst = |ink: Rgb, fills: &[Rgb; 3]| {
            fills
                .iter()
                .map(|&f| contrast(ink, f))
                .fold(f32::MAX, f32::min)
        };
        let (dark_ink, light_ink) = (tint(0.14), Rgb::WHITE);
        let seed = Oklch::from_rgb(input.accent);
        let mut fill = seed;
        let on_accent = if worst(dark_ink, &variants(fill)) >= worst(light_ink, &variants(fill)) {
            dark_ink
        } else {
            light_ink
        };
        // A mid-tone accent can fail with both inks. Keep the ink and move the
        // fill away from it until the text is readable on all three states.
        let away = if on_accent == dark_ink { 0.01 } else { -0.01 };
        for _ in 0..100 {
            if worst(on_accent, &variants(fill)) >= MUTED_CONTRAST {
                break;
            }
            fill = fill.with_l((fill.l + away).clamp(0.0, 1.0));
        }
        let [mut accent, accent_hover, accent_active] = variants(fill);
        if fill == seed {
            accent = input.accent; // avoid a rounding drift when nothing moved
        }
        let accent_subtle = mix(raised, accent, if dark { 0.16 } else { 0.12 });
        let accent_fg = ensure_contrast(
            accent,
            &[bg, surface, raised, accent_subtle],
            COMPONENT_CONTRAST,
        );
        let focus = accent_fg;

        let status = |l_dark: f32, l_light: f32, c: f32, h: f32| {
            let seed = Oklch {
                l: if dark { l_dark } else { l_light },
                c,
                h,
            }
            .to_rgb();
            ensure_contrast(seed, &surfaces, MUTED_CONTRAST)
        };

        Self {
            dark,
            bg,
            surface,
            raised,
            hover,
            pressed,
            border,
            border_strong,
            text,
            text_muted,
            text_disabled,
            accent,
            accent_hover,
            accent_active,
            accent_subtle,
            on_accent,
            accent_fg,
            focus,
            success: status(0.80, 0.48, 0.16, 150.0),
            warning: status(0.84, 0.52, 0.15, 80.0),
            error: status(0.72, 0.52, 0.19, 25.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(bg: &str, fg: &str, accent: &str, dark: bool) -> ThemeInput {
        ThemeInput {
            background: bg.parse().unwrap(),
            foreground: fg.parse().unwrap(),
            accent: accent.parse().unwrap(),
            dark,
        }
    }

    /// Real Omarchy theme values plus awkward cases.
    fn themes() -> Vec<(&'static str, ThemeInput)> {
        vec![
            ("azure-glow", input("#0a0f1a", "#a8dfff", "#00aaff", true)),
            (
                "catppuccin-mocha",
                input("#1e1e2e", "#cdd6f4", "#89b4fa", true),
            ),
            (
                "catppuccin-latte",
                input("#eff1f5", "#4c4f69", "#1e66f5", false),
            ),
            (
                "solarized-light",
                input("#fdf6e3", "#657b83", "#268bd2", false),
            ),
            ("pure-black", input("#000000", "#ffffff", "#ffffff", true)),
            (
                "pure-white-yellow",
                input("#ffffff", "#000000", "#ffff00", false),
            ),
            (
                "dim-foreground",
                input("#1a1b26", "#565f89", "#7aa2f7", true),
            ),
            ("fallback-dark", ThemeInput::FALLBACK_DARK),
            ("fallback-light", ThemeInput::FALLBACK_LIGHT),
        ]
    }

    const ACCENT_PRESETS: [&str; 6] = [
        "#00d5ff", "#ff375f", "#ffd166", "#a78bfa", "#f8fafc", "#44ff88",
    ];

    fn check(name: &str, p: &Palette) {
        let surfaces = [p.bg, p.surface, p.raised, p.hover, p.pressed];
        for (label, fg, min) in [
            ("text", p.text, TEXT_CONTRAST),
            ("text_muted", p.text_muted, MUTED_CONTRAST),
            ("success", p.success, MUTED_CONTRAST),
            ("warning", p.warning, MUTED_CONTRAST),
            ("error", p.error, MUTED_CONTRAST),
        ] {
            for bg in surfaces {
                let got = contrast(fg, bg);
                assert!(
                    got >= min - 0.02,
                    "{name}: {label} {fg} on {bg} is {got:.2}, needs {min}"
                );
            }
        }
        for bg in [p.bg, p.surface, p.raised] {
            for (label, fg) in [
                ("accent_fg", p.accent_fg),
                ("focus", p.focus),
                ("border_strong", p.border_strong),
            ] {
                let got = contrast(fg, bg);
                assert!(
                    got >= COMPONENT_CONTRAST - 0.02,
                    "{name}: {label} {fg} on {bg} is {got:.2}"
                );
            }
        }
        for fill in [p.accent, p.accent_hover, p.accent_active] {
            let got = contrast(p.on_accent, fill);
            assert!(
                got >= MUTED_CONTRAST - 0.02,
                "{name}: on_accent {} on {fill} is {got:.2}",
                p.on_accent
            );
        }
    }

    #[test]
    fn every_theme_meets_the_contrast_targets() {
        for (name, theme) in themes() {
            check(name, &Palette::generate(theme));
        }
    }

    #[test]
    fn every_accent_preset_meets_the_targets_in_both_modes() {
        for accent in ACCENT_PRESETS {
            for base in [ThemeInput::FALLBACK_DARK, ThemeInput::FALLBACK_LIGHT] {
                let theme = ThemeInput {
                    accent: accent.parse().unwrap(),
                    ..base
                };
                check(
                    &format!("{accent} dark={}", base.dark),
                    &Palette::generate(theme),
                );
            }
        }
    }

    #[test]
    fn dark_surfaces_step_up_and_light_surfaces_step_down() {
        let d = Palette::generate(ThemeInput::FALLBACK_DARK);
        let l = |c: Rgb| Oklch::from_rgb(c).l;
        assert!(l(d.bg) < l(d.surface) && l(d.surface) < l(d.raised) && l(d.raised) < l(d.hover));
        let p = Palette::generate(ThemeInput::FALLBACK_LIGHT);
        assert!(l(p.raised) > l(p.surface) && l(p.surface) > l(p.bg) - 0.001);
        assert!(l(p.hover) < l(p.raised) && l(p.pressed) < l(p.hover));
    }

    #[test]
    fn a_passing_accent_is_kept() {
        let p = Palette::generate(ThemeInput::FALLBACK_DARK);
        assert_eq!(p.accent, ThemeInput::FALLBACK_DARK.accent);
    }

    #[test]
    fn a_pale_accent_on_a_light_theme_stays_a_pale_fill_with_a_darker_mark() {
        let yellow: Rgb = "#ffd166".parse().unwrap();
        let p = Palette::generate(ThemeInput {
            accent: yellow,
            ..ThemeInput::FALLBACK_LIGHT
        });
        assert_eq!(p.accent, yellow, "the fill keeps the chosen colour");
        assert!(Oklch::from_rgb(p.accent_fg).l < Oklch::from_rgb(yellow).l);
        assert!((Oklch::from_rgb(p.accent_fg).h - Oklch::from_rgb(yellow).h).abs() < 10.0);
    }

    #[test]
    fn a_foreground_on_the_wrong_side_falls_back_to_readable_text() {
        // A dark theme that ships a dark foreground must not produce dark text.
        let theme = ThemeInput {
            foreground: "#101010".parse().unwrap(),
            ..ThemeInput::FALLBACK_DARK
        };
        check("wrong-side-foreground", &Palette::generate(theme));
    }
}
