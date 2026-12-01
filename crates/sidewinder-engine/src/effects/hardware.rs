// SPDX-License-Identifier: GPL-2.0-or-later
use std::f32::consts::TAU;

use sidewinder_core::Rgb;

use super::{BLUE, DIRECTION, ROSE, SPEED, colour, hash};
use crate::colour::{hsv, lerp, scale};
use crate::effect::{Effect, EffectId, Kind, RenderContext};
use crate::frame::Frame;
use crate::layout::{Layout, LedKind};
use crate::params::ParamSpec;

fn fill(layout: &Layout, frame: &mut Frame, colour: Rgb) {
    for (index, _) in layout.leds() {
        frame.set(index, colour);
    }
}

/// One steady colour.
pub struct Static;

impl Effect for Static {
    fn id(&self) -> EffectId {
        EffectId::STATIC
    }
    fn name(&self) -> &'static str {
        "Static"
    }
    fn blurb(&self) -> &'static str {
        "One steady colour across the board."
    }
    fn kind(&self) -> Kind {
        Kind::Firmware
    }
    fn params(&self) -> &'static [ParamSpec] {
        const SPECS: &[ParamSpec] = &[colour("colour", "Colour", BLUE)];
        SPECS
    }
    fn accepts_underglow_overrides(&self) -> bool {
        true
    }
    fn render(&self, ctx: &RenderContext<'_>, frame: &mut Frame) {
        fill(ctx.layout, frame, ctx.colour("colour"));
    }
}

/// Fades one or two colours in and out.
pub struct Breathing;

/// Seconds for one fade up and down.
const BREATH_SECONDS: f32 = 4.0;

impl Effect for Breathing {
    fn id(&self) -> EffectId {
        EffectId::BREATHING
    }
    fn name(&self) -> &'static str {
        "Breathing"
    }
    fn blurb(&self) -> &'static str {
        "Fades one or two colours in and out."
    }
    fn kind(&self) -> Kind {
        Kind::Firmware
    }
    fn params(&self) -> &'static [ParamSpec] {
        const SPECS: &[ParamSpec] = &[
            colour("colour", "First colour", BLUE),
            colour("colour2", "Second colour", ROSE),
        ];
        SPECS
    }
    fn animated(&self) -> bool {
        true
    }
    fn render(&self, ctx: &RenderContext<'_>, frame: &mut Frame) {
        let cycles = ctx.time / BREATH_SECONDS;
        let phase = cycles.fract();
        // The picture never goes fully dark; the hardware dips lower.
        let level = 0.15 + 0.85 * (0.5 - 0.5 * (TAU * phase).cos());
        let base = if (cycles.floor() as i64) % 2 == 0 {
            ctx.colour("colour")
        } else {
            ctx.colour("colour2")
        };
        fill(ctx.layout, frame, scale(base, level));
    }
    fn swatch(&self, ctx: &RenderContext<'_>) -> [Rgb; 6] {
        let (a, b) = (ctx.colour("colour"), ctx.colour("colour2"));
        [
            scale(a, 0.3),
            scale(a, 0.7),
            a,
            lerp(a, b, 0.5),
            b,
            scale(b, 0.5),
        ]
    }
}

/// Cycles every key through the whole spectrum together.
pub struct Spectrum;

/// Seconds for one full trip around the colour wheel.
const SPECTRUM_SECONDS: f32 = 10.0;

impl Effect for Spectrum {
    fn id(&self) -> EffectId {
        EffectId::SPECTRUM
    }
    fn name(&self) -> &'static str {
        "Spectrum cycling"
    }
    fn blurb(&self) -> &'static str {
        "A smooth rainbow through every colour."
    }
    fn kind(&self) -> Kind {
        Kind::Firmware
    }
    fn params(&self) -> &'static [ParamSpec] {
        &[]
    }
    fn animated(&self) -> bool {
        true
    }
    fn render(&self, ctx: &RenderContext<'_>, frame: &mut Frame) {
        fill(ctx.layout, frame, hsv(ctx.time / SPECTRUM_SECONDS));
    }
    fn swatch(&self, _ctx: &RenderContext<'_>) -> [Rgb; 6] {
        std::array::from_fn(|i| hsv(0.55 + i as f32 / 6.0 * 0.4))
    }
}

/// A rainbow wave across the board.
pub struct Wave;

impl Effect for Wave {
    fn id(&self) -> EffectId {
        EffectId::WAVE
    }
    fn name(&self) -> &'static str {
        "Wave"
    }
    fn blurb(&self) -> &'static str {
        "A colour wave across the keys and edge LEDs."
    }
    fn kind(&self) -> Kind {
        Kind::Firmware
    }
    fn params(&self) -> &'static [ParamSpec] {
        const SPECS: &[ParamSpec] = &[SPEED, DIRECTION];
        SPECS
    }
    fn animated(&self) -> bool {
        true
    }
    fn render(&self, ctx: &RenderContext<'_>, frame: &mut Frame) {
        // Seconds per trip: 12 s at the slowest, 2 s at the fastest.
        let seconds = 12.0 - 10.0 * ctx.unit("speed");
        let travelled = ctx.time / seconds;
        let sign = if ctx.choice("direction") == "left" {
            1.0
        } else {
            -1.0
        };
        for (index, led) in ctx.layout.leds() {
            frame.set(index, hsv(led.x + sign * travelled));
        }
    }
}

/// Keys light up when pressed, then fade.
pub struct Reactive;

/// Seconds between simulated key presses.
const PRESS_INTERVAL: f32 = 0.55;

impl Effect for Reactive {
    fn id(&self) -> EffectId {
        EffectId::REACTIVE
    }
    fn name(&self) -> &'static str {
        "Reactive"
    }
    fn blurb(&self) -> &'static str {
        "Keys light when pressed, then fade."
    }
    fn kind(&self) -> Kind {
        Kind::Firmware
    }
    fn params(&self) -> &'static [ParamSpec] {
        const SPECS: &[ParamSpec] = &[colour("colour", "Colour", BLUE), SPEED];
        SPECS
    }
    fn animated(&self) -> bool {
        true
    }
    fn render(&self, ctx: &RenderContext<'_>, frame: &mut Frame) {
        let lit = ctx.colour("colour");
        let rest = scale(lit, 0.12);
        fill(ctx.layout, frame, rest);
        // Fade time: 1.6 s at the slowest, 0.6 s at the fastest.
        let fade = 1.6 - ctx.unit("speed");
        let keys: Vec<usize> = ctx
            .layout
            .leds()
            .filter(|(_, led)| matches!(led.kind, LedKind::Key { .. }))
            .map(|(i, _)| i)
            .collect();
        if keys.is_empty() {
            return;
        }
        let latest = (ctx.time / PRESS_INTERVAL).floor() as i64;
        // Strongest glow per key; a key pressed twice shows the fresher press.
        let mut glow: Vec<(usize, f32)> = Vec::new();
        for press in (latest - 3).max(0)..=latest {
            let age = ctx.time - press as f32 * PRESS_INTERVAL;
            if age >= fade {
                continue;
            }
            let index = keys[(hash(press as u32, 7) * keys.len() as f32) as usize % keys.len()];
            let strength = 1.0 - age / fade;
            match glow.iter_mut().find(|(i, _)| *i == index) {
                Some((_, best)) => *best = best.max(strength),
                None => glow.push((index, strength)),
            }
        }
        for (index, strength) in glow {
            frame.set(index, lerp(rest, lit, strength));
        }
    }
    fn swatch(&self, ctx: &RenderContext<'_>) -> [Rgb; 6] {
        let lit = ctx.colour("colour");
        let rest = scale(lit, 0.12);
        [rest, rest, lit, lerp(lit, rest, 0.5), rest, rest]
    }
}

/// Random keys sparkle.
pub struct Starlight;

impl Effect for Starlight {
    fn id(&self) -> EffectId {
        EffectId::STARLIGHT
    }
    fn name(&self) -> &'static str {
        "Starlight"
    }
    fn blurb(&self) -> &'static str {
        "Random keys sparkle in your colours."
    }
    fn kind(&self) -> Kind {
        Kind::Firmware
    }
    fn params(&self) -> &'static [ParamSpec] {
        const SPECS: &[ParamSpec] = &[
            colour("colour", "First colour", BLUE),
            colour("colour2", "Second colour", ROSE),
            SPEED,
        ];
        SPECS
    }
    fn animated(&self) -> bool {
        true
    }
    fn render(&self, ctx: &RenderContext<'_>, frame: &mut Frame) {
        let (a, b) = (ctx.colour("colour"), ctx.colour("colour2"));
        let rest = scale(b, 0.08);
        // Twinkles per LED per second: 0.25 at the slowest, 1 at the fastest.
        let rate = 0.25 + 0.75 * ctx.unit("speed");
        for (index, _) in ctx.layout.leds() {
            let phase = hash(index as u32, 11);
            let u = (ctx.time * rate + phase).rem_euclid(1.0);
            // Each twinkle lasts a fifth of the cycle and swells then fades.
            let swell = if u < 0.2 {
                (std::f32::consts::PI * u / 0.2).sin()
            } else {
                0.0
            };
            let spark = if hash(index as u32, 13) < 0.5 { a } else { b };
            frame.set(index, lerp(rest, spark, swell));
        }
    }
    fn swatch(&self, ctx: &RenderContext<'_>) -> [Rgb; 6] {
        let (a, b) = (ctx.colour("colour"), ctx.colour("colour2"));
        let rest = scale(b, 0.08);
        [rest, a, rest, rest, b, rest]
    }
}

/// Per-key colours, painted by hand on the Matrix screen.
pub struct Direct;

impl Effect for Direct {
    fn id(&self) -> EffectId {
        EffectId::DIRECT
    }
    fn name(&self) -> &'static str {
        "Custom keys"
    }
    fn blurb(&self) -> &'static str {
        "Paint individual keys in the Matrix tab."
    }
    fn kind(&self) -> Kind {
        Kind::Firmware
    }
    fn params(&self) -> &'static [ParamSpec] {
        const SPECS: &[ParamSpec] = &[colour("colour", "Base colour", BLUE)];
        SPECS
    }
    fn accepts_key_overrides(&self) -> bool {
        true
    }
    fn accepts_underglow_overrides(&self) -> bool {
        true
    }
    fn render(&self, ctx: &RenderContext<'_>, frame: &mut Frame) {
        fill(ctx.layout, frame, ctx.colour("colour"));
    }
}
