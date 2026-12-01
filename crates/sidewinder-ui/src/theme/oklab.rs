// SPDX-License-Identifier: GPL-2.0-or-later
//! Perceptual colour maths: OKLab/OKLCH conversion, mixing and WCAG contrast.
//!
//! Colours are derived in OKLCH so that equal steps in lightness look equal,
//! whatever the hue. Contrast is the WCAG 2.x ratio on relative luminance.

// The OKLab matrices are published with more digits than an f32 holds; keep
// them verbatim so they can be checked against the reference.
#![allow(clippy::excessive_precision)]

use sidewinder_core::Rgb;

/// A colour in OKLCH: lightness 0..1, chroma 0..~0.4, hue in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklch {
    /// Perceptual lightness, 0 (black) to 1 (white).
    pub l: f32,
    /// Chroma (colourfulness). 0 is grey.
    pub c: f32,
    /// Hue angle in degrees.
    pub h: f32,
}

fn to_linear(channel: u8) -> f32 {
    let c = f32::from(channel) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(linear: f32) -> f32 {
    let c = linear.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn to_byte(unit: f32) -> u8 {
    (unit.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn oklab_of(rgb: Rgb) -> [f32; 3] {
    let (r, g, b) = (to_linear(rgb.r), to_linear(rgb.g), to_linear(rgb.b));
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

/// Linear sRGB for an OKLab colour, not clamped.
fn linear_of(lab: [f32; 3]) -> [f32; 3] {
    let [big_l, a, b] = lab;
    let l = (big_l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m = (big_l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s = (big_l - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
    ]
}

fn rgb_of(lab: [f32; 3]) -> Rgb {
    let [r, g, b] = linear_of(lab);
    Rgb::new(
        to_byte(from_linear(r)),
        to_byte(from_linear(g)),
        to_byte(from_linear(b)),
    )
}

fn in_gamut(lab: [f32; 3]) -> bool {
    const EPS: f32 = 0.000_5;
    linear_of(lab)
        .iter()
        .all(|v| (-EPS..=1.0 + EPS).contains(v))
}

impl Oklch {
    /// Convert from sRGB.
    #[must_use]
    pub fn from_rgb(rgb: Rgb) -> Self {
        let [l, a, b] = oklab_of(rgb);
        let c = a.hypot(b);
        let h = if c < 1e-4 {
            0.0
        } else {
            b.atan2(a).to_degrees().rem_euclid(360.0)
        };
        Self { l, c, h }
    }

    /// Convert to sRGB. A colour outside the sRGB gamut keeps its lightness
    /// and hue and loses chroma until it fits.
    #[must_use]
    pub fn to_rgb(self) -> Rgb {
        let l = self.l.clamp(0.0, 1.0);
        let lab = |c: f32| {
            let h = self.h.to_radians();
            [l, c * h.cos(), c * h.sin()]
        };
        if in_gamut(lab(self.c)) {
            return rgb_of(lab(self.c));
        }
        let (mut low, mut high) = (0.0_f32, self.c.max(0.0));
        for _ in 0..24 {
            let mid = (low + high) / 2.0;
            if in_gamut(lab(mid)) {
                low = mid
            } else {
                high = mid
            }
        }
        rgb_of(lab(low))
    }

    /// The same colour with a different lightness.
    #[must_use]
    pub fn with_l(self, l: f32) -> Self {
        Self { l, ..self }
    }

    /// The same colour with a different chroma.
    #[must_use]
    pub fn with_c(self, c: f32) -> Self {
        Self { c, ..self }
    }
}

/// Blend `a` toward `b` in OKLab. `t` is 0 for `a` and 1 for `b`.
#[must_use]
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let (x, y) = (oklab_of(a), oklab_of(b));
    rgb_of([
        x[0] + (y[0] - x[0]) * t,
        x[1] + (y[1] - x[1]) * t,
        x[2] + (y[2] - x[2]) * t,
    ])
}

/// WCAG relative luminance.
#[must_use]
pub fn luminance(rgb: Rgb) -> f32 {
    0.2126 * to_linear(rgb.r) + 0.7152 * to_linear(rgb.g) + 0.0722 * to_linear(rgb.b)
}

/// WCAG contrast ratio, 1 to 21.
#[must_use]
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Move `fg` in lightness, keeping hue and as much chroma as fits, until its
/// contrast with every colour in `backgrounds` is at least `min`. Returns `fg`
/// unchanged if it already passes.
///
/// The direction is the one that works for all backgrounds: lighter on dark
/// backgrounds, darker on light ones. If the backgrounds straddle mid-grey and
/// neither direction reaches `min`, the best result found is returned.
#[must_use]
pub fn ensure_contrast(fg: Rgb, backgrounds: &[Rgb], min: f32) -> Rgb {
    let passes = |c: Rgb| backgrounds.iter().all(|&bg| contrast(c, bg) >= min);
    if passes(fg) {
        return fg;
    }
    let start = Oklch::from_rgb(fg);
    let mean_luminance =
        backgrounds.iter().map(|&bg| luminance(bg)).sum::<f32>() / backgrounds.len().max(1) as f32;
    let directions = if mean_luminance < 0.4 {
        [1.0, 0.0]
    } else {
        [0.0, 1.0]
    };
    let mut best = fg;
    let mut best_floor = 0.0_f32;
    for extreme in directions {
        // Contrast grows monotonically as lightness moves away from the
        // background, so bisect between the start and the extreme.
        let (mut near, mut far) = (start.l, extreme);
        if !passes(start.with_l(far).to_rgb()) {
            let floor = backgrounds
                .iter()
                .map(|&bg| contrast(start.with_l(far).to_rgb(), bg))
                .fold(f32::MAX, f32::min);
            if floor > best_floor {
                best_floor = floor;
                best = start.with_l(far).to_rgb();
            }
            continue;
        }
        for _ in 0..24 {
            let mid = (near + far) / 2.0;
            if passes(start.with_l(mid).to_rgb()) {
                far = mid
            } else {
                near = mid
            }
        }
        return start.with_l(far).to_rgb();
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(hex: &str) -> Rgb {
        hex.parse().unwrap()
    }

    #[test]
    fn contrast_matches_wcag_reference_values() {
        assert!((contrast(Rgb::BLACK, Rgb::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(Rgb::WHITE, Rgb::WHITE) - 1.0).abs() < 1e-6);
        // #767676 on white is the well-known 4.54:1 AA boundary grey.
        assert!((contrast(rgb("#767676"), Rgb::WHITE) - 4.54).abs() < 0.02);
    }

    #[test]
    fn oklch_round_trips_in_gamut_colours() {
        for hex in [
            "#000000", "#ffffff", "#0a0f1a", "#00aaff", "#a8dfff", "#1e66f5", "#ff375f",
        ] {
            let colour = rgb(hex);
            let back = Oklch::from_rgb(colour).to_rgb();
            let off = (i16::from(colour.r) - i16::from(back.r))
                .abs()
                .max((i16::from(colour.g) - i16::from(back.g)).abs())
                .max((i16::from(colour.b) - i16::from(back.b)).abs());
            assert!(off <= 1, "{hex} came back as {back}");
        }
    }

    #[test]
    fn known_oklch_values() {
        let white = Oklch::from_rgb(Rgb::WHITE);
        assert!((white.l - 1.0).abs() < 0.001 && white.c < 0.001);
        let red = Oklch::from_rgb(rgb("#ff0000"));
        assert!((red.l - 0.628).abs() < 0.002, "{red:?}");
        assert!((red.c - 0.258).abs() < 0.002, "{red:?}");
        assert!((red.h - 29.2).abs() < 0.5, "{red:?}");
    }

    #[test]
    fn out_of_gamut_colours_keep_lightness_and_hue() {
        let vivid = Oklch {
            l: 0.9,
            c: 0.35,
            h: 200.0,
        };
        let fitted = Oklch::from_rgb(vivid.to_rgb());
        assert!((fitted.l - 0.9).abs() < 0.02);
        assert!(fitted.c < 0.35);
        assert!((fitted.h - 200.0).abs() < 6.0);
    }

    #[test]
    fn mix_ends_and_midpoint() {
        let (a, b) = (rgb("#102030"), rgb("#f0e0d0"));
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        let mid = Oklch::from_rgb(mix(Rgb::BLACK, Rgb::WHITE, 0.5));
        assert!((mid.l - 0.5).abs() < 0.01);
    }

    #[test]
    fn ensure_contrast_reaches_the_target_on_dark_and_light() {
        let dark = [rgb("#0a0f1a")];
        let light = [rgb("#eff1f5")];
        let on_dark = ensure_contrast(rgb("#33445a"), &dark, 7.0);
        let on_light = ensure_contrast(rgb("#aab4c8"), &light, 7.0);
        assert!(contrast(on_dark, dark[0]) >= 7.0);
        assert!(contrast(on_light, light[0]) >= 7.0);
        // Hue survives the adjustment.
        let before = Oklch::from_rgb(rgb("#33445a")).h;
        assert!((Oklch::from_rgb(on_dark).h - before).abs() < 8.0);
    }

    #[test]
    fn ensure_contrast_leaves_passing_colours_alone() {
        let bg = [Rgb::BLACK];
        assert_eq!(ensure_contrast(Rgb::WHITE, &bg, 7.0), Rgb::WHITE);
    }

    #[test]
    fn ensure_contrast_handles_several_backgrounds() {
        let bgs = [rgb("#0a0f1a"), rgb("#2a3a55")];
        let fixed = ensure_contrast(rgb("#445577"), &bgs, 4.5);
        assert!(bgs.iter().all(|&bg| contrast(fixed, bg) >= 4.5));
    }
}
