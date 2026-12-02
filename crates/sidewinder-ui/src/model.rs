// SPDX-License-Identifier: GPL-2.0-or-later
//! What the UI edits. The lighting settings are the engine's [`Settings`]; the
//! matrix and lightbar edits are per-LED overrides. Nothing here is sent to a
//! keyboard in this phase.

use std::collections::BTreeMap;

use sidewinder_core::{Rgb, Side};
use sidewinder_engine::{EffectId, Overrides, Value};
pub use sidewinder_engine::{MIN_BRIGHTNESS, Settings};

/// Keys painted on the Matrix screen, by matrix `(row, col)`. A key that was not
/// painted takes the Custom keys base colour, so a board can never end up all
/// black by leaving keys alone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatrixState {
    /// Painted keys.
    pub painted: BTreeMap<(u8, u8), Rgb>,
}

/// Underglow colours chosen on the Lightbar screen. An LED that is not listed
/// follows the effect.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LightbarState {
    /// Custom colour per LED, by strip and index.
    pub custom: BTreeMap<(Side, u8), Rgb>,
}

/// Everything that is applied to the keyboard together, and what a profile
/// stores.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Document {
    /// Effect, its parameters and brightness.
    pub lighting: Settings,
    /// Per-key colours for the "Custom keys" effect.
    pub matrix: MatrixState,
    /// Underglow colours.
    pub lightbar: LightbarState,
}

impl Document {
    /// The base colour of Custom keys: what every unpainted key shows. It is the
    /// shared `colour` parameter, so it follows the colour of Static.
    #[must_use]
    pub fn base_colour(&self) -> Rgb {
        let spec = EffectId::DIRECT
            .effect()
            .params()
            .iter()
            .find(|spec| spec.id == "colour")
            .expect("Custom keys declares a colour");
        match self.lighting.params.value(spec) {
            Value::Colour(colour) => colour,
            _ => Rgb::WHITE,
        }
    }

    /// Set the Custom keys base colour.
    pub fn set_base_colour(&mut self, colour: Rgb) {
        self.lighting.params.set("colour", Value::Colour(colour));
    }

    /// The colour of the key at a matrix cell in Custom keys.
    #[must_use]
    pub fn key_colour(&self, row: u8, col: u8) -> Rgb {
        self.matrix
            .painted
            .get(&(row, col))
            .copied()
            .unwrap_or_else(|| self.base_colour())
    }

    /// The document of a stored profile: its settings, painted keys and custom
    /// underglow.
    #[must_use]
    pub fn from_parts(lighting: Settings, overrides: Overrides) -> Self {
        Self {
            lighting,
            matrix: MatrixState {
                painted: overrides.keys,
            },
            lightbar: LightbarState {
                custom: overrides.underglow,
            },
        }
    }

    /// The per-LED overrides for the engine.
    #[must_use]
    pub fn overrides(&self) -> Overrides {
        Overrides {
            keys: self.matrix.painted.clone(),
            underglow: self.lightbar.custom.clone(),
        }
    }
}

/// Colours offered as one-click choices.
///
/// They are chosen for the keyboard, not the screen: an LED mixes its colour
/// from three emitters, and a pale colour (every channel high, such as
/// `#a78bfa` or `#ff375f`) looks washed out there. These keep one or two
/// channels full and the rest off, so they look saturated on the board.
pub const COLOUR_PRESETS: [Rgb; 6] = [
    Rgb::new(0x00, 0xd5, 0xff),
    Rgb::new(0x00, 0xff, 0x40),
    Rgb::new(0xff, 0x00, 0x00),
    Rgb::new(0xff, 0xc8, 0x00),
    Rgb::new(0x80, 0x00, 0xff),
    Rgb::new(0xff, 0xff, 0xff),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_document_is_visible() {
        let doc = Document::default();
        assert!(doc.lighting.brightness >= MIN_BRIGHTNESS);
        assert_ne!(doc.base_colour(), Rgb::BLACK);
    }

    #[test]
    fn unpainted_keys_take_the_base_colour_and_painted_keys_their_own() {
        let mut doc = Document::default();
        doc.set_base_colour(Rgb::new(1, 2, 3));
        doc.matrix.painted.insert((0, 1), Rgb::new(9, 9, 9));
        assert_eq!(doc.key_colour(0, 1), Rgb::new(9, 9, 9));
        assert_eq!(doc.key_colour(0, 2), Rgb::new(1, 2, 3));
    }
}
