// SPDX-License-Identifier: GPL-2.0-or-later
//! The built-in effects.
//!
//! Firmware effects run on the keyboard itself; their code here renders a
//! picture of what the firmware does so the preview can show it. Reactive and
//! starlight depend on key presses and chance on the real device, so the
//! preview simulates them with a fixed, repeating pattern.

mod hardware;
mod rainbow;

use sidewinder_core::Rgb;

use crate::effect::Effect;
use crate::params::{ChoiceOption, ParamKind, ParamSpec};

pub use hardware::{Breathing, Direct, Reactive, Spectrum, Starlight, Static, Wave};
pub use rainbow::{
    FASTEST_CYCLE_SECONDS, GRADIENT_SPAN_ROWS, SLOWEST_CYCLE_SECONDS, VerticalRainbow,
    cycle_seconds,
};

/// The registry, in display order.
pub static ALL: &[&dyn Effect] = &[
    &Static,
    &Breathing,
    &Spectrum,
    &Wave,
    &Reactive,
    &Starlight,
    &VerticalRainbow,
    &Direct,
];

const fn colour(id: &'static str, label: &'static str, default: Rgb) -> ParamSpec {
    ParamSpec {
        id,
        label,
        kind: ParamKind::Colour { default },
    }
}

/// The first colour, #00aaff.
const BLUE: Rgb = Rgb::new(0x00, 0xaa, 0xff);
/// The second colour, a full red: a pale red looks washed out on an LED.
const RED: Rgb = Rgb::new(0xff, 0x00, 0x00);

const SPEED: ParamSpec = ParamSpec {
    id: "speed",
    label: "Speed",
    kind: ParamKind::Slider {
        min: 1,
        max: 100,
        default: 50,
        low: "Slower",
        high: "Faster",
        unit: "%",
    },
};

const DIRECTION: ParamSpec = ParamSpec {
    id: "direction",
    label: "Direction",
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

/// A cheap deterministic hash into 0..1, so a pattern repeats exactly.
fn hash(a: u32, b: u32) -> f32 {
    let n = a.wrapping_mul(73_856_093) ^ b.wrapping_mul(19_349_663);
    f32::from((n.wrapping_mul(2_654_435_761) >> 24) as u8) / 255.0
}
