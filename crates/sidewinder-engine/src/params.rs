// SPDX-License-Identifier: GPL-2.0-or-later
use std::collections::BTreeMap;

use sidewinder_core::Rgb;

/// A parameter value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// A colour.
    Colour(Rgb),
    /// A whole number, for sliders.
    Int(i32),
    /// The id of one option of a choice.
    Choice(&'static str),
    /// An on/off switch.
    Toggle(bool),
}

/// One option of a [`ParamKind::Choice`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceOption {
    /// Stable id stored in profiles.
    pub id: &'static str,
    /// Text shown to the user.
    pub label: &'static str,
}

/// What kind of control a parameter needs, with its limits and default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    /// A colour.
    Colour {
        /// Starting colour. Never black.
        default: Rgb,
    },
    /// A whole number in a range.
    Slider {
        /// Lowest value.
        min: i32,
        /// Highest value.
        max: i32,
        /// Starting value.
        default: i32,
        /// Label for the low end, for example "Slower".
        low: &'static str,
        /// Label for the high end, for example "Faster".
        high: &'static str,
        /// Unit shown after the value, for example "%".
        unit: &'static str,
    },
    /// One of a few options.
    Choice {
        /// The options, in display order.
        options: &'static [ChoiceOption],
        /// Id of the starting option.
        default: &'static str,
    },
    /// An on/off switch.
    Toggle {
        /// Starting state.
        default: bool,
    },
}

/// Describes one parameter of an effect. A UI builds its control from this, so
/// a new effect needs no UI code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParamSpec {
    /// Stable id. Effects that share an id share the stored value, so choosing
    /// another effect keeps your colour.
    pub id: &'static str,
    /// Label shown to the user.
    pub label: &'static str,
    /// Control type and limits.
    pub kind: ParamKind,
}

impl ParamSpec {
    /// The value used when none is stored.
    #[must_use]
    pub fn default_value(&self) -> Value {
        match self.kind {
            ParamKind::Colour { default } => Value::Colour(default),
            ParamKind::Slider { default, .. } => Value::Int(default),
            ParamKind::Choice { default, .. } => Value::Choice(default),
            ParamKind::Toggle { default } => Value::Toggle(default),
        }
    }

    /// `value` if it is valid for this spec, otherwise the default: the right
    /// type, a number clamped into range, a choice that exists.
    #[must_use]
    pub fn resolve(&self, value: Option<&Value>) -> Value {
        match (self.kind, value) {
            (ParamKind::Colour { .. }, Some(Value::Colour(c))) => Value::Colour(*c),
            (ParamKind::Slider { min, max, .. }, Some(Value::Int(n))) => {
                Value::Int((*n).clamp(min, max))
            }
            (ParamKind::Choice { options, .. }, Some(Value::Choice(id)))
                if options.iter().any(|o| o.id == *id) =>
            {
                Value::Choice(id)
            }
            (ParamKind::Toggle { .. }, Some(Value::Toggle(on))) => Value::Toggle(*on),
            _ => self.default_value(),
        }
    }
}

/// Stored parameter values, by id. One map serves every effect: an effect reads
/// the ids it declares and falls back to defaults for the rest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Params(BTreeMap<&'static str, Value>);

impl Params {
    /// No stored values; every read gives the effect's default.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The stored value for `id`, if any.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Value> {
        self.0.get(id)
    }

    /// Store a value.
    pub fn set(&mut self, id: &'static str, value: Value) {
        self.0.insert(id, value);
    }

    /// The value of `spec`, stored or default.
    #[must_use]
    pub fn value(&self, spec: &ParamSpec) -> Value {
        spec.resolve(self.get(spec.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEED: ParamSpec = ParamSpec {
        id: "speed",
        label: "Speed",
        kind: ParamKind::Slider {
            min: 1,
            max: 100,
            default: 50,
            low: "",
            high: "",
            unit: "%",
        },
    };
    const SIDE: ParamSpec = ParamSpec {
        id: "side",
        label: "Side",
        kind: ParamKind::Choice {
            options: &[
                ChoiceOption {
                    id: "left",
                    label: "Left",
                },
                ChoiceOption {
                    id: "right",
                    label: "Right",
                },
            ],
            default: "right",
        },
    };

    #[test]
    fn a_missing_value_is_the_default() {
        assert_eq!(Params::new().value(&SPEED), Value::Int(50));
    }

    #[test]
    fn numbers_are_clamped_into_range() {
        let mut params = Params::new();
        params.set("speed", Value::Int(500));
        assert_eq!(params.value(&SPEED), Value::Int(100));
        params.set("speed", Value::Int(-4));
        assert_eq!(params.value(&SPEED), Value::Int(1));
    }

    #[test]
    fn a_value_of_the_wrong_type_or_an_unknown_choice_falls_back_to_the_default() {
        let mut params = Params::new();
        params.set("speed", Value::Colour(Rgb::WHITE));
        assert_eq!(params.value(&SPEED), Value::Int(50));
        params.set("side", Value::Choice("up"));
        assert_eq!(params.value(&SIDE), Value::Choice("right"));
        params.set("side", Value::Choice("left"));
        assert_eq!(params.value(&SIDE), Value::Choice("left"));
    }
}
