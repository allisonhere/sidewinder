// SPDX-License-Identifier: GPL-2.0-or-later
use sidewinder_core::Rgb;

/// Fully saturated, full-value colour for a hue in turns (1.0 is a full
/// rotation). This is the same HSV wheel the existing vertical rainbow uses.
#[must_use]
pub fn hsv(hue: f32) -> Rgb {
    let h = hue.rem_euclid(1.0);
    let sector = (h * 6.0).floor();
    let f = h * 6.0 - sector;
    let (r, g, b) = match sector as u8 % 6 {
        0 => (1.0, f, 0.0),
        1 => (1.0 - f, 1.0, 0.0),
        2 => (0.0, 1.0, f),
        3 => (0.0, 1.0 - f, 1.0),
        4 => (f, 0.0, 1.0),
        _ => (1.0, 0.0, 1.0 - f),
    };
    Rgb::new(byte(r), byte(g), byte(b))
}

fn byte(unit: f32) -> u8 {
    (unit.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Multiply a colour by `factor` (0 is black, 1 is unchanged).
#[must_use]
pub fn scale(colour: Rgb, factor: f32) -> Rgb {
    let f = factor.clamp(0.0, 1.0);
    let ch = |c: u8| (f32::from(c) * f).round() as u8;
    Rgb::new(ch(colour.r), ch(colour.g), ch(colour.b))
}

/// Linear blend from `a` to `b`; `t` of 0 is `a` and 1 is `b`.
#[must_use]
pub fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Rgb::new(ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_hits_the_primary_and_secondary_colours() {
        assert_eq!(hsv(0.0), Rgb::new(255, 0, 0));
        assert_eq!(hsv(1.0 / 3.0), Rgb::new(0, 255, 0));
        assert_eq!(hsv(2.0 / 3.0), Rgb::new(0, 0, 255));
        assert_eq!(hsv(1.0 / 6.0), Rgb::new(255, 255, 0));
    }

    #[test]
    fn hsv_wraps_in_both_directions() {
        assert_eq!(hsv(1.25), hsv(0.25));
        assert_eq!(hsv(-0.25), hsv(0.75));
    }

    #[test]
    fn scale_and_lerp_ends() {
        let c = Rgb::new(200, 100, 50);
        assert_eq!(scale(c, 1.0), c);
        assert_eq!(scale(c, 0.0), Rgb::BLACK);
        assert_eq!(scale(c, 0.5), Rgb::new(100, 50, 25));
        assert_eq!(lerp(Rgb::BLACK, Rgb::WHITE, 0.0), Rgb::BLACK);
        assert_eq!(lerp(Rgb::BLACK, Rgb::WHITE, 1.0), Rgb::WHITE);
    }
}
