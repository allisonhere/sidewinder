// SPDX-License-Identifier: GPL-2.0-or-later
//! The lighting settings the UI edits. In this phase they are mock data: the
//! effect catalogue mirrors the effects that work today, and nothing is sent
//! to a keyboard.

use std::collections::BTreeMap;

use sidewinder_core::{Rgb, Side};

/// Lowest brightness the keyboard accepts. Below this the keys are hard to
/// see, which the project treats as a serious regression.
pub const MIN_BRIGHTNESS: u8 = 35;

/// An effect the app can apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EffectId {
    /// One steady colour.
    Static,
    /// Fades one colour in and out.
    Breathing,
    /// Cycles through the spectrum.
    Spectrum,
    /// A colour wave sweeping sideways.
    Wave,
    /// Keys light when pressed.
    Reactive,
    /// Random keys sparkle.
    Starlight,
    /// A rainbow scrolling down the board, composited by software.
    VerticalRainbow,
    /// Per-key colours painted by hand.
    Direct,
}

impl EffectId {
    /// Whether the Lightbar screen's colours can be sent together with this
    /// effect. Firmware effects run the whole board, so only a steady colour or
    /// per-key colours (both plain per-LED data) can carry custom underglow.
    #[must_use]
    pub fn combines_with_lightbar(self) -> bool {
        matches!(self, Self::Static | Self::Direct)
    }
}

/// Where an effect runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectKind {
    /// The keyboard's firmware runs it by itself.
    Firmware,
    /// The sidewinder daemon computes frames and streams them.
    Software,
}

/// How many colours an effect takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colours {
    /// None; the effect chooses its own.
    None,
    /// One colour.
    One,
    /// Two colours.
    Two,
}

/// Static facts about an effect, used to build its controls.
#[derive(Debug, Clone, Copy)]
pub struct EffectInfo {
    /// Identifier.
    pub id: EffectId,
    /// Name shown to the user.
    pub name: &'static str,
    /// One-line description.
    pub blurb: &'static str,
    /// Where it runs.
    pub kind: EffectKind,
    /// How many colours it takes.
    pub colours: Colours,
    /// Whether it has a speed control.
    pub speed: bool,
    /// Whether it has a direction control.
    pub direction: bool,
}

/// Every effect that works today, in display order.
pub const EFFECTS: [EffectInfo; 8] = [
    EffectInfo {
        id: EffectId::Static,
        name: "Static",
        blurb: "One steady colour across the board.",
        kind: EffectKind::Firmware,
        colours: Colours::One,
        speed: false,
        direction: false,
    },
    EffectInfo {
        id: EffectId::Breathing,
        name: "Breathing",
        blurb: "Fades one or two colours in and out.",
        kind: EffectKind::Firmware,
        colours: Colours::Two,
        speed: false,
        direction: false,
    },
    EffectInfo {
        id: EffectId::Spectrum,
        name: "Spectrum cycling",
        blurb: "A smooth rainbow through every colour.",
        kind: EffectKind::Firmware,
        colours: Colours::None,
        speed: false,
        direction: false,
    },
    EffectInfo {
        id: EffectId::Wave,
        name: "Wave",
        blurb: "A colour wave across the keys and edge LEDs.",
        kind: EffectKind::Firmware,
        colours: Colours::None,
        speed: true,
        direction: true,
    },
    EffectInfo {
        id: EffectId::Reactive,
        name: "Reactive",
        blurb: "Keys light when pressed, then fade.",
        kind: EffectKind::Firmware,
        colours: Colours::One,
        speed: true,
        direction: false,
    },
    EffectInfo {
        id: EffectId::Starlight,
        name: "Starlight",
        blurb: "Random keys sparkle in your colours.",
        kind: EffectKind::Firmware,
        colours: Colours::Two,
        speed: true,
        direction: false,
    },
    EffectInfo {
        id: EffectId::VerticalRainbow,
        name: "Vertical rainbow",
        blurb: "A rainbow that scrolls down the board.",
        kind: EffectKind::Software,
        colours: Colours::None,
        speed: true,
        direction: false,
    },
    EffectInfo {
        id: EffectId::Direct,
        name: "Custom keys",
        blurb: "Paint individual keys in the Matrix tab.",
        kind: EffectKind::Firmware,
        colours: Colours::One,
        speed: false,
        direction: false,
    },
];

/// Look up an effect's facts.
#[must_use]
pub fn info(id: EffectId) -> &'static EffectInfo {
    EFFECTS
        .iter()
        .find(|e| e.id == id)
        .expect("every EffectId is in EFFECTS")
}

/// Wave direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Moves toward the left edge.
    Left,
    /// Moves toward the right edge.
    Right,
}

/// Everything the Lighting screen edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightingState {
    /// Selected effect.
    pub effect: EffectId,
    /// First colour.
    pub primary: Rgb,
    /// Second colour, for effects that take two.
    pub secondary: Rgb,
    /// Brightness in percent, never below [`MIN_BRIGHTNESS`].
    pub brightness: u8,
    /// Speed in percent for effects that have one.
    pub speed: u8,
    /// Wave direction.
    pub direction: Direction,
}

impl Default for LightingState {
    /// The restore colour from `SAFETY.md`: visible, never black.
    fn default() -> Self {
        Self {
            effect: EffectId::Static,
            primary: Rgb::new(0x00, 0xaa, 0xff),
            secondary: Rgb::new(0xff, 0x37, 0x5f),
            brightness: 65,
            speed: 50,
            direction: Direction::Right,
        }
    }
}

/// Per-key colours painted on the Matrix screen. A key that was not painted
/// takes `base`, so a board can never end up all black by leaving keys alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixState {
    /// Colour of every key that has not been painted.
    pub base: Rgb,
    /// Painted keys, by matrix `(row, col)`.
    pub painted: BTreeMap<(u8, u8), Rgb>,
}

impl Default for MatrixState {
    fn default() -> Self {
        Self {
            base: Rgb::new(0x00, 0xaa, 0xff),
            painted: BTreeMap::new(),
        }
    }
}

impl MatrixState {
    /// The colour of the key at a matrix cell.
    #[must_use]
    pub fn colour(&self, row: u8, col: u8) -> Rgb {
        self.painted.get(&(row, col)).copied().unwrap_or(self.base)
    }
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
    /// Effect, colours, brightness, speed, direction.
    pub lighting: LightingState,
    /// Per-key colours for the "Custom keys" effect.
    pub matrix: MatrixState,
    /// Underglow colours.
    pub lightbar: LightbarState,
}

/// Colours offered as one-click choices.
pub const COLOUR_PRESETS: [Rgb; 6] = [
    Rgb::new(0x00, 0xd5, 0xff),
    Rgb::new(0x44, 0xff, 0x88),
    Rgb::new(0xff, 0x37, 0x5f),
    Rgb::new(0xff, 0xd1, 0x66),
    Rgb::new(0xa7, 0x8b, 0xfa),
    Rgb::new(0xff, 0xff, 0xff),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_has_exactly_one_catalogue_entry() {
        for entry in EFFECTS {
            assert_eq!(EFFECTS.iter().filter(|e| e.id == entry.id).count(), 1);
            assert_eq!(info(entry.id).name, entry.name);
        }
    }

    #[test]
    fn the_default_state_is_visible() {
        let state = LightingState::default();
        assert!(state.brightness >= MIN_BRIGHTNESS);
        assert_ne!(state.primary, Rgb::BLACK);
    }
}
