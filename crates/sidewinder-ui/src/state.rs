// SPDX-License-Identifier: GPL-2.0-or-later
//! What the window remembers between runs: the look you chose and the draft you
//! were editing. It is a small JSON file next to the profiles. Nothing here is
//! what the keyboard shows; the daemon knows that.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sidewinder_core::Rgb;
use sidewinder_ipc::{OverridesWire, SettingsWire};

use crate::model::Document;
use crate::theme::{AccentChoice, Appearance, ManualMode, ThemeSource};

/// The file format version.
const VERSION: u32 = 1;

/// Everything the window restores at the next start.
#[derive(Debug, Clone, PartialEq)]
pub struct Remembered {
    /// Theme source, mode and accent.
    pub appearance: Appearance,
    /// The colour offered under "Custom" accent, kept even while the theme
    /// accent is in use.
    pub custom_accent: Rgb,
    /// Whether previews animate.
    pub animate: bool,
    /// The lighting being edited, applied or not.
    pub draft: Document,
    /// Whether the window looks for a new release by itself.
    pub check_updates: bool,
}

/// The file as written.
#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    appearance: AppearanceFile,
    animate: bool,
    draft: DraftFile,
    #[serde(default = "yes")]
    check_updates: bool,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
struct AppearanceFile {
    /// `omarchy` or `manual`.
    source: String,
    /// `dark` or `light`, used by the manual source.
    mode: String,
    /// A custom accent, or null for the theme's own.
    accent: Option<Rgb>,
    custom_accent: Rgb,
}

#[derive(Serialize, Deserialize)]
struct DraftFile {
    settings: SettingsWire,
    #[serde(default)]
    overrides: OverridesWire,
}

impl Remembered {
    /// The JSON text of this state.
    #[must_use]
    pub fn to_json(&self) -> String {
        let (source, mode, accent) = (
            match self.appearance.source {
                ThemeSource::Omarchy => "omarchy",
                ThemeSource::Manual => "manual",
            },
            match self.appearance.manual_mode {
                ManualMode::Dark => "dark",
                ManualMode::Light => "light",
            },
            match self.appearance.accent {
                AccentChoice::Theme => None,
                AccentChoice::Custom(colour) => Some(colour),
            },
        );
        let file = File {
            version: VERSION,
            appearance: AppearanceFile {
                source: source.to_owned(),
                mode: mode.to_owned(),
                accent,
                custom_accent: self.custom_accent,
            },
            animate: self.animate,
            draft: DraftFile {
                settings: SettingsWire::from_settings(&self.draft.lighting),
                overrides: OverridesWire::from_overrides(&self.draft.overrides()),
            },
            check_updates: self.check_updates,
        };
        let mut text = serde_json::to_string_pretty(&file).unwrap_or_default();
        text.push('\n');
        text
    }

    /// Read a state back. The draft passes the engine's safety rules, as
    /// anything read from a file must: a dim or black value in an edited file
    /// never reaches the editor.
    ///
    /// # Errors
    /// The text is not a state file of this version.
    pub fn from_json(text: &str) -> Result<Self, String> {
        let file: File = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if file.version != VERSION {
            return Err(format!("unknown version {}", file.version));
        }
        let appearance = Appearance {
            source: match file.appearance.source.as_str() {
                "omarchy" => ThemeSource::Omarchy,
                "manual" => ThemeSource::Manual,
                other => return Err(format!("unknown theme source `{other}`")),
            },
            manual_mode: match file.appearance.mode.as_str() {
                "dark" => ManualMode::Dark,
                "light" => ManualMode::Light,
                other => return Err(format!("unknown mode `{other}`")),
            },
            accent: file
                .appearance
                .accent
                .map_or(AccentChoice::Theme, AccentChoice::Custom),
        };
        let mut settings = file
            .draft
            .settings
            .into_settings()
            .map_err(|e| e.to_string())?;
        let mut overrides = file
            .draft
            .overrides
            .into_overrides()
            .map_err(|e| e.to_string())?;
        sidewinder_engine::sanitize(&mut settings, &mut overrides);
        Ok(Self {
            appearance,
            custom_accent: file.appearance.custom_accent,
            animate: file.animate,
            draft: Document::from_parts(settings, overrides),
            check_updates: file.check_updates,
        })
    }
}

/// Where the state lives, if anywhere. Tests use none so they never touch the
/// user's files.
#[derive(Debug, Clone, Default)]
pub struct Storage(Option<PathBuf>);

impl Storage {
    /// No storage: nothing is read or written.
    #[must_use]
    pub fn none() -> Self {
        Self(None)
    }

    /// A state file at `path`.
    #[must_use]
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self(Some(path.into()))
    }

    /// `$XDG_CONFIG_HOME/sidewinder/ui.json`, else `~/.config/sidewinder/ui.json`.
    #[must_use]
    pub fn default_location() -> Self {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")));
        Self(base.map(|b| b.join("sidewinder/ui.json")))
    }

    /// Read the remembered state. A missing file is a first run. A file that
    /// cannot be understood is kept as `ui.json.corrupt` and ignored, so the
    /// next save cannot destroy it.
    #[must_use]
    pub fn load(&self) -> Option<Remembered> {
        let path = self.0.as_ref()?;
        let text = std::fs::read_to_string(path).ok()?;
        match Remembered::from_json(&text) {
            Ok(state) => Some(state),
            Err(why) => {
                eprintln!("sidewinder: ignoring {}: {why}", path.display());
                let mut kept = path.as_os_str().to_owned();
                kept.push(".corrupt");
                // Best effort: losing a preferences file is not worth failing over.
                let _ = std::fs::copy(path, kept);
                None
            }
        }
    }

    /// Write the state atomically. Failures are reported, never fatal: the
    /// window works without remembering.
    pub fn save(&self, state: &Remembered) {
        let Some(path) = &self.0 else { return };
        let result = (|| {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut temp = path.as_os_str().to_owned();
            temp.push(format!(".tmp-{}", std::process::id()));
            let temp = PathBuf::from(temp);
            std::fs::write(&temp, state.to_json())?;
            std::fs::rename(&temp, path).inspect_err(|_| {
                let _ = std::fs::remove_file(&temp);
            })
        })();
        if let Err(e) = result {
            eprintln!("sidewinder: could not save {}: {e}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use sidewinder_engine::{EffectId, Value};

    use super::*;

    fn sample() -> Remembered {
        let mut draft = Document::default();
        draft.lighting.effect = EffectId::DIRECT;
        draft.lighting.brightness = 72;
        draft
            .lighting
            .params
            .set("colour", Value::Colour(Rgb::new(1, 2, 3)));
        draft.matrix.painted.insert((2, 5), Rgb::new(255, 0, 0));
        draft
            .lightbar
            .custom
            .insert((sidewinder_core::Side::Right, 3), Rgb::new(0, 255, 0));
        Remembered {
            appearance: Appearance {
                source: ThemeSource::Manual,
                manual_mode: ManualMode::Light,
                accent: AccentChoice::Custom(Rgb::new(0x80, 0, 0xff)),
            },
            custom_accent: Rgb::new(0x80, 0, 0xff),
            animate: false,
            draft,
            check_updates: false,
        }
    }

    #[test]
    fn a_state_survives_the_round_trip_through_text() {
        let state = sample();
        assert_eq!(Remembered::from_json(&state.to_json()).unwrap(), state);
    }

    #[test]
    fn a_file_from_before_update_checks_still_loads_with_them_on() {
        let mut state = sample();
        state.check_updates = true;
        let mut json: serde_json::Value = serde_json::from_str(&state.to_json()).unwrap();
        json.as_object_mut().unwrap().remove("check_updates");
        let loaded = Remembered::from_json(&json.to_string()).unwrap();
        assert!(loaded.check_updates);
    }

    #[test]
    fn values_read_from_a_file_pass_the_safety_rules() {
        let mut state = sample();
        state.draft.lighting.brightness = 72;
        let text = state
            .to_json()
            .replace("\"brightness\": 72", "\"brightness\": 5")
            .replace("\"#010203\"", "\"#000000\"");
        let read = Remembered::from_json(&text).unwrap();
        assert!(read.draft.lighting.brightness >= sidewinder_engine::MIN_BRIGHTNESS);
        assert_ne!(read.draft.base_colour(), Rgb::BLACK);
    }

    #[test]
    fn a_file_of_another_version_or_with_unknown_words_is_refused() {
        let text = sample().to_json();
        assert!(Remembered::from_json(&text.replace("\"version\": 1", "\"version\": 2")).is_err());
        assert!(Remembered::from_json(&text.replace("manual", "automatic")).is_err());
        assert!(Remembered::from_json("not json").is_err());
    }

    #[test]
    fn a_damaged_file_is_kept_aside_and_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.json");
        std::fs::write(&path, "{ nonsense").unwrap();
        assert!(Storage::at(&path).load().is_none());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("ui.json.corrupt")).unwrap(),
            "{ nonsense"
        );
    }

    #[test]
    fn saving_creates_the_folder_and_leaves_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/ui.json");
        let storage = Storage::at(&path);
        storage.save(&sample());
        assert_eq!(storage.load().unwrap(), sample());
        let names: Vec<_> = std::fs::read_dir(dir.path().join("nested"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names.len(), 1, "{names:?}");
    }
}
