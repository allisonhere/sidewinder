// SPDX-License-Identifier: GPL-2.0-or-later
//! Reads the active Omarchy theme.
//!
//! Omarchy keeps the active theme under
//! `~/.local/state/omarchy/current/theme/colors.toml`. `accent`, `background`
//! and `foreground` are always present; a light theme adds `mode = "light"`.
//! `theme.generation` next to it changes whenever the theme is switched.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use sidewinder_core::Rgb;

use super::palette::ThemeInput;

#[derive(Deserialize)]
struct ColorsToml {
    accent: Rgb,
    background: Rgb,
    foreground: Rgb,
    mode: Option<String>,
}

/// Parse the text of a `colors.toml`.
///
/// # Errors
/// Returns the TOML error if a required colour is missing or malformed.
pub fn parse(text: &str) -> Result<ThemeInput, toml::de::Error> {
    let colours: ColorsToml = toml::from_str(text)?;
    Ok(ThemeInput {
        background: colours.background,
        foreground: colours.foreground,
        accent: colours.accent,
        dark: colours.mode.as_deref() != Some("light"),
    })
}

/// Directory of the active theme, honouring `XDG_STATE_HOME`.
#[must_use]
pub fn current_theme_dir() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".local/state")))?;
    Some(state.join("omarchy/current/theme"))
}

/// Load the active theme. `None` if Omarchy is not installed or the file is
/// unreadable; callers fall back to the built-in theme.
#[must_use]
pub fn load_current() -> Option<ThemeInput> {
    load_from(&current_theme_dir()?)
}

/// Load the theme in `dir`, a directory like [`current_theme_dir`].
#[must_use]
pub fn load_from(dir: &Path) -> Option<ThemeInput> {
    let text = std::fs::read_to_string(dir.join("colors.toml")).ok()?;
    parse(&text).ok()
}

/// The active theme's display name, for example `Azure Glow`.
#[must_use]
pub fn current_theme_name() -> Option<String> {
    name_from(&current_theme_dir()?)
}

/// The display name of the theme in `dir`.
#[must_use]
pub fn name_from(dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(dir.with_file_name("theme.name")).ok()?;
    Some(title_case(raw.trim()))
}

/// What `theme.generation` holds: it changes whenever the theme is switched, so
/// comparing it is a cheap way to notice a switch.
#[must_use]
pub fn generation_of(dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(dir.with_file_name("theme.generation")).ok()?;
    Some(raw.trim().to_owned())
}

/// `azure-glow` -> `Azure Glow`, the way Omarchy prints theme names.
fn title_case(slug: &str) -> String {
    slug.split('-')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const AZURE_GLOW: &str = r##"
accent = "#00aaff"
selection = "#a8dfff"

background = "#0a0f1a"
foreground = "#a8dfff"

color0 = "#0a0f1a"
color15 = "#ffffff"
"##;

    #[test]
    fn theme_names_are_title_cased() {
        assert_eq!(title_case("azure-glow"), "Azure Glow");
        assert_eq!(title_case("catppuccin"), "Catppuccin");
        assert_eq!(title_case(""), "");
    }

    #[test]
    fn dark_theme_has_no_mode() {
        let theme = parse(AZURE_GLOW).unwrap();
        assert!(theme.dark);
        assert_eq!(theme.background, "#0a0f1a".parse().unwrap());
        assert_eq!(theme.foreground, "#a8dfff".parse().unwrap());
        assert_eq!(theme.accent, "#00aaff".parse().unwrap());
    }

    #[test]
    fn mode_light_marks_a_light_theme() {
        let text = format!("mode = \"light\"\n{AZURE_GLOW}");
        assert!(!parse(&text).unwrap().dark);
    }

    #[test]
    fn a_missing_required_colour_is_an_error() {
        assert!(parse("accent = \"#00aaff\"\nbackground = \"#000000\"").is_err());
    }

    #[test]
    fn a_malformed_colour_is_an_error() {
        let text = AZURE_GLOW.replace("#00aaff", "blue");
        assert!(parse(&text).is_err());
    }
}
