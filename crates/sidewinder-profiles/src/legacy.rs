// SPDX-License-Identifier: GPL-2.0-or-later
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value as Json;
use sidewinder_core::Rgb;
use sidewinder_engine::{EffectId, MIN_BRIGHTNESS, Overrides, Params, Settings, Value};

use crate::collection::{Collection, Profile};
use crate::store::{StoreError, config_file, io_error};

/// Where the old Node app kept its profiles:
/// `$XDG_CONFIG_HOME/razer-keyboard-ui/profiles.json`, else under
/// `$HOME/.config`.
#[must_use]
pub fn legacy_path() -> PathBuf {
    config_file(
        std::env::var("XDG_CONFIG_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
        "razer-keyboard-ui",
    )
}

/// Read profiles from the old Node app's JSON file. The file is only read.
///
/// Mapping: `effectId` is the engine effect id (a profile with an unknown
/// effect is skipped), `primaryColor` becomes `colour`, `secondaryColor`
/// `colour2`, `speed` (old range 0 to 100) `speed` clamped to 1 to 100, and
/// brightness is raised to at least [`MIN_BRIGHTNESS`]. `lightbarLinked` is
/// dropped: it chose whether the old app's lightbar followed the keys, which
/// the new engine expresses as underglow overrides per profile instead, so
/// there is nothing equivalent to carry over. The result is sanitised and its
/// ids made unique exactly as [`crate::Store::load`] does.
///
/// # Errors
/// [`StoreError::Io`] if the file cannot be read (including when it does not
/// exist), [`StoreError::Corrupt`] if it is not the expected JSON, and
/// [`StoreError::Invalid`] if no profile can be imported.
pub fn import_legacy(path: &Path) -> Result<Collection, StoreError> {
    let bytes = fs::read(path).map_err(|e| io_error("read", path, &e))?;
    let corrupt = |why: String| StoreError::Corrupt {
        path: path.to_owned(),
        why,
    };
    let json: Json = serde_json::from_slice(&bytes).map_err(|e| corrupt(e.to_string()))?;
    let raw = json
        .get("profiles")
        .and_then(Json::as_array)
        .ok_or_else(|| corrupt("no `profiles` list".into()))?;
    let profiles = raw.iter().filter_map(legacy_profile).collect();
    let active = json
        .get("activeProfileId")
        .and_then(Json::as_str)
        .map(str::to_owned);
    Collection::tidy(profiles, active)
}

fn legacy_profile(raw: &Json) -> Option<Profile> {
    let text = |key: &str| raw.get(key).and_then(Json::as_str).unwrap_or("");
    let effect = EffectId::parse(text("effectId").trim())?;
    let mut params = Params::new();
    for (key, field) in [("colour", "primaryColor"), ("colour2", "secondaryColor")] {
        if let Ok(colour) = text(field).trim().parse::<Rgb>() {
            params.set(key, Value::Colour(colour));
        }
    }
    if let Some(speed) = raw.get("speed").and_then(Json::as_f64) {
        #[allow(clippy::cast_possible_truncation)]
        params.set("speed", Value::Int(speed.round().clamp(1.0, 100.0) as i32));
    }
    let brightness = raw
        .get("brightness")
        .and_then(Json::as_f64)
        .map_or(72.0, f64::round)
        .clamp(f64::from(MIN_BRIGHTNESS), 100.0);
    Some(Profile {
        id: text("id").to_owned(),
        name: text("name").to_owned(),
        settings: Settings {
            effect,
            params,
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            brightness: brightness as u8,
        },
        overrides: Overrides::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r##"{
      "profiles": [
        {"id":"daily","name":"Allie Daily","effectId":"static","brightness":72,
         "primaryColor":"#00D5FF","secondaryColor":"#a78bfa","lightbarLinked":true},
        {"id":"old","name":"Old","effectId":"audio-pulse","brightness":50,
         "primaryColor":"#ffffff","secondaryColor":"#ffffff","lightbarLinked":true},
        {"id":"night","name":"Night","effectId":"breathing","brightness":28,
         "primaryColor":"#a78bfa","secondaryColor":"#ff375f","lightbarLinked":false},
        {"id":"focus","name":"Focus","effectId":"wave","brightness":55,
         "primaryColor":"#00d5ff","secondaryColor":"#ffd166","lightbarLinked":false,"speed":0},
        {"id":"focus","name":"Fast","effectId":"wave","brightness":90,
         "primaryColor":"#00d5ff","secondaryColor":"#ffd166","speed":250}
      ],
      "activeProfileId": "night"
    }"##;

    fn imported() -> Collection {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        fs::write(&path, FIXTURE).unwrap();
        let c = import_legacy(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), FIXTURE);
        c
    }

    #[test]
    fn legacy_profiles_are_mapped_and_unknown_effects_skipped() {
        let c = imported();
        let ids: Vec<_> = c.profiles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["daily", "night", "focus", "focus-2"]);
        assert_eq!(c.active.as_deref(), Some("night"));
        let daily = &c.profiles[0].settings;
        assert_eq!(
            daily.params.get("colour"),
            Some(&Value::Colour(Rgb::new(0, 213, 255)))
        );
        assert_eq!(daily.brightness, 72);
        let night = &c.profiles[1].settings;
        assert_eq!(night.brightness, 35);
        assert_eq!(
            night.params.get("colour2"),
            Some(&Value::Colour(Rgb::new(255, 55, 95)))
        );
    }

    #[test]
    fn legacy_speed_is_clamped_into_the_new_range() {
        let c = imported();
        assert_eq!(
            c.profiles[2].settings.params.get("speed"),
            Some(&Value::Int(1))
        );
        assert_eq!(
            c.profiles[3].settings.params.get("speed"),
            Some(&Value::Int(100))
        );
    }

    #[test]
    fn a_missing_legacy_file_is_io_and_a_non_store_is_corrupt() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            import_legacy(&dir.path().join("none.json")),
            Err(StoreError::Io(_))
        ));
        let path = dir.path().join("x.json");
        fs::write(&path, "[]").unwrap();
        assert!(matches!(
            import_legacy(&path),
            Err(StoreError::Corrupt { .. })
        ));
    }
}
