// SPDX-License-Identifier: GPL-2.0-or-later
use super::SPEED;
use sidewinder_core::Rgb;

use crate::colour::hsv;
use crate::effect::{Effect, EffectId, Kind, RenderContext};
use crate::frame::Frame;
use crate::params::ParamSpec;

/// A rainbow that scrolls down the board. No keyboard firmware does this, so
/// the engine computes every frame and the daemon streams them.
///
/// Ported from the Node implementation: each LED takes the hue of its matrix
/// row, `hue = row / GRADIENT_SPAN_ROWS + offset`, and the offset scrolls once
/// per cycle.
pub struct VerticalRainbow;

/// How many virtual rows one full turn of the colour wheel spans. The board
/// only has 6 rows, so spanning 6 would give hard 60 degree stripes; 14 keeps
/// neighbouring rows about 26 degrees apart, a smooth wash. Lower is more vivid.
pub const GRADIENT_SPAN_ROWS: f32 = 14.0;
/// Seconds for one full cycle at the slowest and fastest speed.
pub const SLOWEST_CYCLE_SECONDS: f32 = 60.0;
/// See [`SLOWEST_CYCLE_SECONDS`].
pub const FASTEST_CYCLE_SECONDS: f32 = 5.0;

/// Seconds per cycle for a speed in percent (0 slowest, 100 fastest).
#[must_use]
pub fn cycle_seconds(speed_percent: i32) -> f32 {
    let s = speed_percent.clamp(0, 100) as f32 / 100.0;
    SLOWEST_CYCLE_SECONDS + (FASTEST_CYCLE_SECONDS - SLOWEST_CYCLE_SECONDS) * s
}

impl Effect for VerticalRainbow {
    fn id(&self) -> EffectId {
        EffectId::VERTICAL_RAINBOW
    }
    fn name(&self) -> &'static str {
        "Vertical rainbow"
    }
    fn blurb(&self) -> &'static str {
        "A rainbow that scrolls down the board."
    }
    fn kind(&self) -> Kind {
        Kind::Software
    }
    fn params(&self) -> &'static [ParamSpec] {
        const SPECS: &[ParamSpec] = &[SPEED];
        SPECS
    }
    fn animated(&self) -> bool {
        true
    }
    fn render(&self, ctx: &RenderContext<'_>, frame: &mut Frame) {
        let offset = (ctx.time / cycle_seconds(ctx.int("speed"))).rem_euclid(1.0);
        for (index, led) in ctx.layout.leds() {
            frame.set(index, hsv(f32::from(led.row) / GRADIENT_SPAN_ROWS + offset));
        }
    }
    fn swatch(&self, _ctx: &RenderContext<'_>) -> [Rgb; 6] {
        // One colour per matrix row, top to bottom, as the board shows it.
        std::array::from_fn(|row| hsv(row as f32 / GRADIENT_SPAN_ROWS))
    }
}
