// SPDX-License-Identifier: GPL-2.0-or-later
use std::fmt;

use sidewinder_core::Rgb;

use crate::compose::{Overrides, Settings};
use crate::frame::Frame;
use crate::layout::Layout;
use crate::params::{ParamKind, Value};

/// The lowest brightness that may be sent. Below it the keys are hard to see,
/// which the project treats as a serious regression.
pub const MIN_BRIGHTNESS: u8 = 35;

/// A software frame whose brightest LED channel is below this is dark.
pub const DARK_THRESHOLD: u8 = 24;

/// Why settings or a frame must not be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// Brightness is under [`MIN_BRIGHTNESS`].
    BrightnessTooLow {
        /// The rejected brightness.
        got: u8,
    },
    /// A colour is pure black, which lights nothing.
    BlackColour {
        /// Where: a parameter label, "painted key" or "underglow".
        what: String,
    },
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BrightnessTooLow { got } => write!(
                f,
                "Brightness {got}% is below {MIN_BRIGHTNESS}%, so the keys would be hard to see."
            ),
            Self::BlackColour { what } => {
                write!(f, "{what} is black, which would turn those LEDs off.")
            }
        }
    }
}

impl std::error::Error for Violation {}

/// Check settings and overrides against the safety rules. Nothing that fails
/// this may be sent to a keyboard.
///
/// # Errors
/// Returns the first rule broken.
pub fn check(settings: &Settings, overrides: &Overrides) -> Result<(), Violation> {
    if settings.brightness < MIN_BRIGHTNESS {
        return Err(Violation::BrightnessTooLow {
            got: settings.brightness,
        });
    }
    for spec in settings.effect.effect().params() {
        let is_colour = matches!(spec.kind, ParamKind::Colour { .. });
        if is_colour && settings.params.value(spec) == Value::Colour(Rgb::BLACK) {
            return Err(Violation::BlackColour {
                what: spec.label.to_owned(),
            });
        }
    }
    if overrides.keys.values().any(|&c| c == Rgb::BLACK) {
        return Err(Violation::BlackColour {
            what: "A painted key".to_owned(),
        });
    }
    if overrides.underglow.values().any(|&c| c == Rgb::BLACK) {
        return Err(Violation::BlackColour {
            what: "An underglow colour".to_owned(),
        });
    }
    Ok(())
}

/// Make settings and overrides safe instead of rejecting them: brightness is
/// raised to the floor, a black colour parameter goes back to its default, and
/// black overrides are dropped. Use when loading stored profiles.
pub fn sanitize(settings: &mut Settings, overrides: &mut Overrides) {
    settings.brightness = settings.brightness.max(MIN_BRIGHTNESS);
    for spec in settings.effect.effect().params() {
        if let (ParamKind::Colour { default }, Value::Colour(Rgb::BLACK)) =
            (spec.kind, settings.params.value(spec))
        {
            settings.params.set(spec.id, Value::Colour(default));
        }
    }
    overrides.keys.retain(|_, c| *c != Rgb::BLACK);
    overrides.underglow.retain(|_, c| *c != Rgb::BLACK);
}

/// Whether a frame, shown at `brightness`, lights nothing visible. A software
/// effect's frames must not be dark.
#[must_use]
pub fn is_dark(frame: &Frame, layout: &Layout, brightness: u8) -> bool {
    let factor = f32::from(brightness) / 100.0;
    layout.leds().all(|(index, _)| {
        let c = frame.get(index);
        let peak = c.r.max(c.g).max(c.b);
        f32::from(peak) * factor < f32::from(DARK_THRESHOLD)
    })
}
