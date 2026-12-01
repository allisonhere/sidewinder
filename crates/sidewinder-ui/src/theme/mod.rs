// SPDX-License-Identifier: GPL-2.0-or-later
//! Theme: design tokens, palette generation, Omarchy integration and the
//! mapping to egui styles.

pub mod oklab;
pub mod omarchy;
pub mod palette;
mod style;
pub mod tokens;

use sidewinder_core::Rgb;

pub use palette::{Palette, ThemeInput};
pub use style::{SEMIBOLD, apply, color, install_fonts, palette, semibold, subtitle};

/// Where the base colours come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeSource {
    /// Follow the active Omarchy theme.
    Omarchy,
    /// Use the built-in dark or light theme.
    Manual,
}

/// Dark or light, used when the source is [`ThemeSource::Manual`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualMode {
    /// Built-in dark theme.
    Dark,
    /// Built-in light theme.
    Light,
}

/// Which accent to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentChoice {
    /// The theme's own accent.
    Theme,
    /// A colour the user picked. Always wins over the theme accent.
    Custom(Rgb),
}

/// The user's appearance settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Appearance {
    /// Base colour source.
    pub source: ThemeSource,
    /// Mode for the built-in theme.
    pub manual_mode: ManualMode,
    /// Accent choice.
    pub accent: AccentChoice,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            source: ThemeSource::Omarchy,
            manual_mode: ManualMode::Dark,
            accent: AccentChoice::Theme,
        }
    }
}

impl Appearance {
    /// Resolve the settings to theme inputs. `omarchy` is the active Omarchy
    /// theme if one could be read; without it the built-in dark theme is used.
    #[must_use]
    pub fn resolve(&self, omarchy: Option<ThemeInput>) -> ThemeInput {
        let base = match (self.source, omarchy) {
            (ThemeSource::Omarchy, Some(theme)) => theme,
            (ThemeSource::Omarchy, None) => ThemeInput::FALLBACK_DARK,
            (ThemeSource::Manual, _) => match self.manual_mode {
                ManualMode::Dark => ThemeInput::FALLBACK_DARK,
                ManualMode::Light => ThemeInput::FALLBACK_LIGHT,
            },
        };
        match self.accent {
            AccentChoice::Theme => base,
            AccentChoice::Custom(accent) => ThemeInput { accent, ..base },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn latte() -> ThemeInput {
        ThemeInput {
            background: "#eff1f5".parse().unwrap(),
            foreground: "#4c4f69".parse().unwrap(),
            accent: "#1e66f5".parse().unwrap(),
            dark: false,
        }
    }

    #[test]
    fn omarchy_source_uses_the_omarchy_theme_including_its_mode() {
        let got = Appearance::default().resolve(Some(latte()));
        assert_eq!(got, latte());
        assert!(!got.dark);
    }

    #[test]
    fn omarchy_source_without_a_theme_falls_back_to_dark() {
        assert_eq!(
            Appearance::default().resolve(None),
            ThemeInput::FALLBACK_DARK
        );
    }

    #[test]
    fn manual_source_ignores_omarchy() {
        let manual = Appearance {
            source: ThemeSource::Manual,
            manual_mode: ManualMode::Light,
            ..Appearance::default()
        };
        assert_eq!(
            manual.resolve(Some(ThemeInput::FALLBACK_DARK)),
            ThemeInput::FALLBACK_LIGHT
        );
    }

    #[test]
    fn a_custom_accent_overrides_the_theme_accent_but_not_the_rest() {
        let pink: Rgb = "#ff375f".parse().unwrap();
        let appearance = Appearance {
            accent: AccentChoice::Custom(pink),
            ..Appearance::default()
        };
        let got = appearance.resolve(Some(latte()));
        assert_eq!(got.accent, pink);
        assert_eq!(
            (got.background, got.foreground, got.dark),
            (latte().background, latte().foreground, false)
        );
    }
}
