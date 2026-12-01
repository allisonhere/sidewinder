// SPDX-License-Identifier: GPL-2.0-or-later
use std::collections::BTreeMap;

use sidewinder_core::{Rgb, Side};

use crate::effect::{EffectId, RenderContext};
use crate::frame::Frame;
use crate::layout::{Layout, LedKind};
use crate::params::Params;

/// The effect, its parameters and the brightness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Which effect.
    pub effect: EffectId,
    /// Parameter values; shared by every effect, see [`Params`].
    pub params: Params,
    /// Brightness in percent. See [`crate::MIN_BRIGHTNESS`] for the floor.
    pub brightness: u8,
}

impl Default for Settings {
    /// The restore colour from the safety notes: static `#00aaff` at 65%.
    fn default() -> Self {
        Self {
            effect: EffectId::STATIC,
            params: Params::new(),
            brightness: 65,
        }
    }
}

/// Per-LED colours that replace single LEDs of an effect's frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overrides {
    /// Painted keys by matrix `(row, col)`. Used by effects that accept key
    /// overrides ("Custom keys").
    pub keys: BTreeMap<(u8, u8), Rgb>,
    /// Custom underglow by strip and index. Used by effects that accept
    /// underglow overrides.
    pub underglow: BTreeMap<(Side, u8), Rgb>,
}

/// Render `settings` at `time` seconds, then lay the overrides the effect
/// accepts over its frame. The result is at full brightness; a software effect's
/// consumer scales it with [`Frame::scaled`], a firmware effect sends the
/// brightness as a command.
#[must_use]
pub fn compose(settings: &Settings, overrides: &Overrides, layout: &Layout, time: f32) -> Frame {
    let effect = settings.effect.effect();
    let ctx = RenderContext {
        effect,
        layout,
        params: &settings.params,
        time,
    };
    let mut frame = Frame::new(layout);
    effect.render(&ctx, &mut frame);
    for (index, led) in layout.leds() {
        let replacement = match &led.kind {
            LedKind::Key { .. } if effect.accepts_key_overrides() => {
                overrides.keys.get(&(led.row, led.col))
            }
            LedKind::Underglow { side, index } if effect.accepts_underglow_overrides() => {
                overrides.underglow.get(&(*side, *index))
            }
            _ => None,
        };
        if let Some(&colour) = replacement {
            frame.set(index, colour);
        }
    }
    frame
}
