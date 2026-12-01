// SPDX-License-Identifier: GPL-2.0-or-later
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use sidewinder_core::{Rgb, Side};
use sidewinder_engine::{EffectId, Overrides, ParamKind, Params, Settings, Value};

/// Why wire data could not be turned into engine types.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WireError {
    /// The effect id is not a registered effect.
    #[error("unknown effect `{0}`")]
    UnknownEffect(String),
    /// A parameter value has the wrong type or is out of shape.
    #[error("parameter `{id}` is invalid: {why}")]
    BadParam {
        /// Parameter id.
        id: String,
        /// What is wrong.
        why: String,
    },
    /// An override key could not be read.
    #[error("override key `{0}` is not understood")]
    BadOverrideKey(String),
}

/// [`Settings`] as JSON: the effect id, brightness and a flat map of parameter
/// values. A colour is `"#rrggbb"`, a slider a number, a choice the option id
/// and a toggle a boolean. Parameters the effect does not declare are ignored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsWire {
    /// Effect id such as `static` or `rainbow-vertical`.
    pub effect: String,
    /// Brightness in percent.
    pub brightness: u8,
    /// Parameter values by id.
    #[serde(default)]
    pub params: BTreeMap<String, Json>,
}

impl SettingsWire {
    /// The wire form of settings.
    #[must_use]
    pub fn from_settings(settings: &Settings) -> Self {
        let effect = settings.effect.effect();
        let params = effect
            .params()
            .iter()
            .map(|spec| {
                let value = match settings.params.value(spec) {
                    Value::Colour(c) => Json::String(c.to_string()),
                    Value::Int(n) => Json::from(n),
                    Value::Choice(id) => Json::String(id.to_owned()),
                    Value::Toggle(on) => Json::Bool(on),
                };
                (spec.id.to_owned(), value)
            })
            .collect();
        Self {
            effect: settings.effect.as_str().to_owned(),
            brightness: settings.brightness,
            params,
        }
    }

    /// Read the wire form back into settings.
    ///
    /// # Errors
    /// An unknown effect, or a parameter of the wrong type.
    pub fn into_settings(&self) -> Result<Settings, WireError> {
        let effect_id = EffectId::parse(&self.effect)
            .ok_or_else(|| WireError::UnknownEffect(self.effect.clone()))?;
        let mut params = Params::new();
        for spec in effect_id.effect().params() {
            let Some(json) = self.params.get(spec.id) else {
                continue;
            };
            let bad = |why: &str| WireError::BadParam {
                id: spec.id.to_owned(),
                why: why.to_owned(),
            };
            let value = match (spec.kind, json) {
                (ParamKind::Colour { .. }, Json::String(text)) => {
                    Value::Colour(text.parse::<Rgb>().map_err(|e| bad(&e.to_string()))?)
                }
                (ParamKind::Slider { .. }, Json::Number(n)) => {
                    let n = n.as_i64().ok_or_else(|| bad("expected a whole number"))?;
                    Value::Int(i32::try_from(n).map_err(|_| bad("number out of range"))?)
                }
                (ParamKind::Choice { options, .. }, Json::String(id)) => {
                    let option = options
                        .iter()
                        .find(|o| o.id == id)
                        .ok_or_else(|| bad("not one of the options"))?;
                    Value::Choice(option.id)
                }
                (ParamKind::Toggle { .. }, Json::Bool(on)) => Value::Toggle(*on),
                _ => return Err(bad("wrong type")),
            };
            params.set(spec.id, value);
        }
        Ok(Settings {
            effect: effect_id,
            params,
            brightness: self.brightness,
        })
    }
}

/// [`Overrides`] as JSON. Keys are `"row,col"`; underglow is `"left:3"` or
/// `"right:0"` (strip and index).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OverridesWire {
    /// Painted keys.
    #[serde(default)]
    pub keys: BTreeMap<String, Rgb>,
    /// Custom underglow.
    #[serde(default)]
    pub underglow: BTreeMap<String, Rgb>,
}

impl OverridesWire {
    /// The wire form of overrides.
    #[must_use]
    pub fn from_overrides(overrides: &Overrides) -> Self {
        Self {
            keys: overrides
                .keys
                .iter()
                .map(|((r, c), v)| (format!("{r},{c}"), *v))
                .collect(),
            underglow: overrides
                .underglow
                .iter()
                .map(|((side, i), v)| (format!("{}:{i}", side_name(*side)), *v))
                .collect(),
        }
    }

    /// Read the wire form back into overrides.
    ///
    /// # Errors
    /// A key that is not `row,col`, or an underglow key that is not `side:index`.
    pub fn into_overrides(&self) -> Result<Overrides, WireError> {
        let mut out = Overrides::default();
        for (key, colour) in &self.keys {
            let bad = || WireError::BadOverrideKey(key.clone());
            let (r, c) = key.split_once(',').ok_or_else(bad)?;
            out.keys.insert(
                (r.parse().map_err(|_| bad())?, c.parse().map_err(|_| bad())?),
                *colour,
            );
        }
        for (key, colour) in &self.underglow {
            let bad = || WireError::BadOverrideKey(key.clone());
            let (side, index) = key.split_once(':').ok_or_else(bad)?;
            let side = match side {
                "left" => Side::Left,
                "right" => Side::Right,
                _ => return Err(bad()),
            };
            out.underglow
                .insert((side, index.parse().map_err(|_| bad())?), *colour);
        }
        Ok(out)
    }
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Left => "left",
        Side::Right => "right",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Settings {
        let mut s = Settings {
            effect: EffectId::STARLIGHT,
            brightness: 72,
            ..Settings::default()
        };
        s.params.set("colour", Value::Colour(Rgb::new(1, 2, 3)));
        s.params.set("speed", Value::Int(33));
        s
    }

    #[test]
    fn settings_round_trip_through_json_text() {
        let wire = SettingsWire::from_settings(&sample());
        let text = serde_json::to_string(&wire).unwrap();
        let back: SettingsWire = serde_json::from_str(&text).unwrap();
        let settings = back.into_settings().unwrap();
        assert_eq!(settings.effect, EffectId::STARLIGHT);
        assert_eq!(settings.brightness, 72);
        assert_eq!(
            settings
                .params
                .value(&EffectId::STARLIGHT.effect().params()[0]),
            Value::Colour(Rgb::new(1, 2, 3))
        );
        assert_eq!(SettingsWire::from_settings(&settings), wire);
    }

    #[test]
    fn the_json_is_flat_and_readable() {
        let text = serde_json::to_string(&SettingsWire::from_settings(&sample())).unwrap();
        assert!(text.contains(r##""colour":"#010203""##), "{text}");
        assert!(text.contains(r#""speed":33"#), "{text}");
    }

    #[test]
    fn unknown_effects_and_bad_parameters_are_errors_not_defaults() {
        let wire = |json: &str| {
            serde_json::from_str::<SettingsWire>(json)
                .unwrap()
                .into_settings()
        };
        assert!(matches!(
            wire(r#"{"effect":"off","brightness":50}"#),
            Err(WireError::UnknownEffect(_))
        ));
        assert!(matches!(
            wire(r#"{"effect":"static","brightness":50,"params":{"colour":"blue"}}"#),
            Err(WireError::BadParam { .. })
        ));
        assert!(matches!(
            wire(r#"{"effect":"wave","brightness":50,"params":{"direction":"up"}}"#),
            Err(WireError::BadParam { .. })
        ));
        assert!(matches!(
            wire(r#"{"effect":"wave","brightness":50,"params":{"speed":"fast"}}"#),
            Err(WireError::BadParam { .. })
        ));
    }

    #[test]
    fn parameters_an_effect_does_not_declare_are_ignored() {
        let settings = serde_json::from_str::<SettingsWire>(
            r##"{"effect":"spectrum","brightness":50,"params":{"colour":"#ff0000","future":1}}"##,
        )
        .unwrap()
        .into_settings()
        .unwrap();
        assert_eq!(settings.effect, EffectId::SPECTRUM);
    }

    #[test]
    fn overrides_round_trip_and_reject_malformed_keys() {
        let mut o = Overrides::default();
        o.keys.insert((2, 5), Rgb::new(9, 8, 7));
        o.underglow.insert((Side::Right, 3), Rgb::new(1, 1, 1));
        let wire = OverridesWire::from_overrides(&o);
        assert_eq!(wire.keys.keys().next().unwrap(), "2,5");
        assert_eq!(wire.underglow.keys().next().unwrap(), "right:3");
        assert_eq!(wire.into_overrides().unwrap(), o);

        let bad = OverridesWire {
            keys: [("x".to_owned(), Rgb::WHITE)].into(),
            ..OverridesWire::default()
        };
        assert!(bad.into_overrides().is_err());
        let bad = OverridesWire {
            underglow: [("up:1".to_owned(), Rgb::WHITE)].into(),
            ..OverridesWire::default()
        };
        assert!(bad.into_overrides().is_err());
    }
}
