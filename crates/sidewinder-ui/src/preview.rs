// SPDX-License-Identifier: GPL-2.0-or-later
//! A still frame of what an effect looks like, for the on-screen keyboard and
//! the effect cards. This is a stand-in: phase 3 replaces it with the shared
//! effect engine so the preview matches the daemon exactly.

use sidewinder_core::{Rgb, Side};

use crate::model::{Direction, EffectId, LightingState};
use crate::theme::oklab::{Oklch, mix};

fn hue(degrees: f32) -> Rgb {
    Oklch {
        l: 0.78,
        c: 0.15,
        h: degrees.rem_euclid(360.0),
    }
    .to_rgb()
}

/// A cheap deterministic hash in 0..1, so the same key always sparkles.
fn scatter(row: u8, col: u8) -> f32 {
    let n = u32::from(row).wrapping_mul(73_856_093) ^ u32::from(col).wrapping_mul(19_349_663);
    f32::from((n.wrapping_mul(2_654_435_761) >> 24) as u8) / 255.0
}

/// Colour of one key. `x` is its horizontal position as 0..1 across the board.
#[must_use]
pub fn key_colour(state: &LightingState, row: u8, col: u8, x: f32, label: &str) -> Rgb {
    match state.effect {
        EffectId::Static | EffectId::Breathing | EffectId::Direct => state.primary,
        EffectId::Spectrum => hue(215.0),
        EffectId::Wave => {
            let along = if state.direction == Direction::Right {
                x
            } else {
                1.0 - x
            };
            hue(along * 300.0 + 20.0)
        }
        EffectId::VerticalRainbow => hue(f32::from(row) / 14.0 * 360.0 + 40.0),
        EffectId::Reactive => {
            if matches!(label, "W" | "A" | "S" | "D") {
                state.secondary_or_white()
            } else {
                mix(state.primary, Rgb::BLACK, 0.55)
            }
        }
        EffectId::Starlight => {
            if scatter(row, col) > 0.78 {
                state.primary
            } else {
                mix(state.secondary, Rgb::BLACK, 0.8)
            }
        }
    }
}

/// Colour of one underglow LED.
#[must_use]
pub fn underglow_colour(state: &LightingState, side: Side, index: u8) -> Rgb {
    let along = f32::from(index) / 8.0;
    match state.effect {
        EffectId::Wave => hue(if side == Side::Left {
            along
        } else {
            1.0 - along
        } * 300.0
            + 20.0),
        EffectId::VerticalRainbow => hue(f32::from(index) / 14.0 * 360.0 + 40.0),
        EffectId::Spectrum => hue(215.0),
        EffectId::Starlight => mix(state.secondary, Rgb::BLACK, 0.8),
        EffectId::Reactive => mix(state.primary, Rgb::BLACK, 0.55),
        EffectId::Static | EffectId::Breathing | EffectId::Direct => state.primary,
    }
}

/// A short run of colours that summarises an effect on its card. Effects that
/// are mostly dark on the keyboard (reactive, starlight) show their lit keys
/// among dim ones so the card still says what the effect does.
#[must_use]
pub fn card_stops(state: &LightingState, effect: EffectId) -> [Rgb; 6] {
    match effect {
        EffectId::Reactive => {
            let dim = mix(state.primary, Rgb::BLACK, 0.7);
            let hit = state.secondary_or_white();
            [dim, dim, hit, mix(hit, dim, 0.5), dim, dim]
        }
        EffectId::Starlight => {
            let dark = mix(state.secondary, Rgb::BLACK, 0.75);
            [dark, state.primary, dark, dark, state.primary, dark]
        }
        _ => {
            let probe = LightingState { effect, ..*state };
            std::array::from_fn(|i| key_colour(&probe, (i % 6) as u8, i as u8, i as f32 / 5.0, ""))
        }
    }
}

impl LightingState {
    fn secondary_or_white(&self) -> Rgb {
        if self.secondary == self.primary {
            Rgb::WHITE
        } else {
            self.secondary
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_lights_every_key_with_the_primary_colour() {
        let state = LightingState::default();
        assert_eq!(key_colour(&state, 2, 5, 0.4, "T"), state.primary);
    }

    #[test]
    fn wave_direction_reverses_the_sweep() {
        let right = LightingState {
            effect: EffectId::Wave,
            direction: Direction::Right,
            ..LightingState::default()
        };
        let left = LightingState {
            direction: Direction::Left,
            ..right
        };
        assert_ne!(
            key_colour(&right, 0, 1, 0.1, "Q"),
            key_colour(&left, 0, 1, 0.1, "Q")
        );
        assert_eq!(
            key_colour(&right, 0, 1, 0.1, "Q"),
            key_colour(&left, 0, 1, 0.9, "Q")
        );
    }

    #[test]
    fn starlight_sparkles_a_minority_of_keys_the_same_way_each_time() {
        let state = LightingState {
            effect: EffectId::Starlight,
            ..LightingState::default()
        };
        let lit = |_: ()| {
            (0..6u8)
                .flat_map(|r| (0..18u8).map(move |c| (r, c)))
                .filter(|&(r, c)| key_colour(&state, r, c, 0.5, "") == state.primary)
                .count()
        };
        let first = lit(());
        assert_eq!(first, lit(()));
        assert!((5..40).contains(&first), "{first} of 108 keys lit");
    }
}
