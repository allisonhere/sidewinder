// SPDX-License-Identifier: GPL-2.0-or-later
//! An sRGB colour with `#rrggbb` text form.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// An 8-bit sRGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgb {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

/// Why a colour string could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a colour; expected six hex digits such as #00aaff")]
pub struct ParseRgbError(String);

impl Rgb {
    /// Black.
    pub const BLACK: Self = Self::new(0, 0, 0);
    /// White.
    pub const WHITE: Self = Self::new(255, 255, 255);

    /// Build a colour from its channels.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

impl FromStr for Rgb {
    type Err = ParseRgbError;

    /// Accepts `#rrggbb` or `rrggbb`, any case.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let digits = text.strip_prefix('#').unwrap_or(text);
        let bad = || ParseRgbError(text.to_owned());
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad());
        }
        let channel = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).map_err(|_| bad());
        Ok(Self::new(channel(0)?, channel(2)?, channel(4)?))
    }
}

impl fmt::Display for Rgb {
    /// Lower-case `#rrggbb`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_with_and_without_hash_in_any_case() {
        assert_eq!("#00AAff".parse(), Ok(Rgb::new(0, 170, 255)));
        assert_eq!("00aaff".parse(), Ok(Rgb::new(0, 170, 255)));
    }

    #[test]
    fn rejects_wrong_length_and_non_hex() {
        for bad in [
            "",
            "#fff",
            "#00aaf",
            "#00aaffee",
            "#00aagg",
            "#+0aaff",
            "0x00aaff",
        ] {
            assert!(bad.parse::<Rgb>().is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn displays_lower_case_and_round_trips() {
        let colour = Rgb::new(10, 15, 26);
        assert_eq!(colour.to_string(), "#0a0f1a");
        assert_eq!(colour.to_string().parse(), Ok(colour));
    }

    #[test]
    fn serde_uses_the_hex_string() {
        #[derive(Serialize, Deserialize, PartialEq, Debug)]
        struct Holder {
            c: Rgb,
        }
        let holder: Holder = serde_json::from_str(r##"{"c":"#a8dfff"}"##).unwrap();
        assert_eq!(holder.c, Rgb::new(168, 223, 255));
        assert_eq!(
            serde_json::to_string(&holder).unwrap(),
            r##"{"c":"#a8dfff"}"##
        );
    }
}
