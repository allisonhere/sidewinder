// SPDX-License-Identifier: GPL-2.0-or-later
//! Device-agnostic types for sidewinder.
//!
//! A [`DeviceDef`] describes one keyboard model as data: USB ids, the LED
//! matrix, the physical key geometry and what the hardware can do. This crate
//! does no I/O; parsing lives in `sidewinder-devices`.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

mod color;

pub use color::{ParseRgbError, Rgb};

/// How a device is connected. A model can appear on several USB ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    /// USB cable.
    Wired,
    /// Dongle or Bluetooth.
    Wireless,
}

/// One USB vendor/product id a model can enumerate as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsbId {
    /// USB vendor id.
    pub vid: u16,
    /// USB product id.
    pub pid: u16,
    /// Connection type for this id.
    pub transport: Transport,
}

/// How far the key geometry has been checked against the physical board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutStatus {
    /// Key widths are assumed (for example standard ANSI units), not measured.
    Provisional,
    /// Measured against the real board.
    Verified,
}

/// A hardware speed range. Raw values are device bytes, not percentages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeedRange {
    /// Raw value that gives the fastest animation.
    pub fastest: u32,
    /// Raw value that gives the slowest animation.
    pub slowest: u32,
    /// True while the bounds are a placeholder awaiting hardware tests.
    #[serde(default)]
    pub provisional: bool,
}

/// A pixel display on the device (for example an OLED).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplaySpec {
    /// Stable id, unique within the device.
    pub id: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Bits per pixel of the upload format.
    pub bpp: u8,
}

/// Size of the electrical LED matrix, gap cells included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Matrix {
    /// Number of matrix rows.
    pub rows: u8,
    /// Number of matrix columns.
    pub cols: u8,
}

/// Which edge strip an underglow LED belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// The strip the vendor calls "left".
    Left,
    /// The strip the vendor calls "right".
    Right,
}

/// An underglow LED. Its matrix cell is real; its physical position is not
/// recorded, so UIs draw these as a schematic strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnderglowLed {
    /// Strip the LED belongs to.
    pub side: Side,
    /// Position along the strip as numbered by the vendor.
    pub index: u8,
    /// Matrix row.
    pub row: u8,
    /// Matrix column.
    pub col: u8,
    /// LED name as the OpenRGB backend reports it.
    pub openrgb: String,
}

fn one() -> f32 {
    1.0
}

/// A physical key with one LED.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyDef {
    /// Short text for the keycap.
    pub label: String,
    /// Matrix column of the key's LED. The row is the row it is listed in.
    pub col: u8,
    /// Width in key units (1.0 = one standard key).
    #[serde(default = "one")]
    pub w: f32,
    /// Empty space before the key, in key units (0 = touching the previous key).
    #[serde(default)]
    pub gap: f32,
    /// LED name as the OpenRGB backend reports it.
    pub openrgb: String,
}

/// One physical row of keys, left to right. Space between keys is each key's
/// `gap`. The index of the row in [`DeviceDef::rows`] is both its matrix row and
/// its vertical position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyRow {
    /// Keys in order.
    pub keys: Vec<KeyDef>,
}

/// A key placed in key units. `y` is the row index and `h` is 1.
#[derive(Debug, Clone, Copy)]
pub struct KeyRect<'a> {
    /// The key.
    pub key: &'a KeyDef,
    /// Matrix row.
    pub row: u8,
    /// Left edge in key units.
    pub x: f32,
    /// Top edge in key units.
    pub y: f32,
    /// Width in key units.
    pub w: f32,
    /// Height in key units.
    pub h: f32,
}

/// A keyboard model described as data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceDef {
    /// Stable id, for example `razer-blackwidow-v4-pro-75`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Vendor id, for example `razer`.
    pub vendor: String,
    /// Protocol driver that talks to this model.
    pub driver: String,
    /// Substring of the name OpenRGB reports for this model (case-insensitive),
    /// used to find the device through the OpenRGB backend.
    #[serde(default)]
    pub openrgb_name: Option<String>,
    /// Whether the key geometry has been measured.
    pub layout_status: LayoutStatus,
    /// USB ids this model enumerates as.
    pub usb: Vec<UsbId>,
    /// Effect ids the firmware runs by itself.
    pub hw_effects: Vec<String>,
    /// Hardware speed range per effect id.
    #[serde(default)]
    pub speed: BTreeMap<String, SpeedRange>,
    /// Pixel displays the device has.
    #[serde(default)]
    pub displays: Vec<DisplaySpec>,
    /// LED matrix size.
    pub matrix: Matrix,
    /// Underglow LEDs.
    pub underglow: Vec<UnderglowLed>,
    /// Key rows, top to bottom; row `n` is matrix row `n`. A matrix may have
    /// more rows than this for LEDs that are not keys.
    pub rows: Vec<KeyRow>,
}

/// Why a [`DeviceDef`] is invalid.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DefError {
    /// The device lists no USB id to match against.
    #[error("device `{0}` lists no USB ids")]
    NoUsbId(String),
    /// The matrix has no rows or no columns.
    #[error("matrix must have at least one row and one column")]
    EmptyMatrix,
    /// More key rows are listed than the matrix has rows.
    #[error("matrix has {expected} rows but {found} key rows are listed")]
    RowCount {
        /// Matrix rows.
        expected: usize,
        /// Key rows listed.
        found: usize,
    },
    /// An LED points outside the matrix.
    #[error("`{name}` is at row {row}, col {col}, outside the {rows}x{cols} matrix")]
    OutOfMatrix {
        /// LED name.
        name: String,
        /// Row of the LED.
        row: u8,
        /// Column of the LED.
        col: u8,
        /// Matrix rows.
        rows: u8,
        /// Matrix columns.
        cols: u8,
    },
    /// Two LEDs claim one matrix cell.
    #[error("row {row}, col {col} is claimed by both `{first}` and `{second}`")]
    CellCollision {
        /// Row of the cell.
        row: u8,
        /// Column of the cell.
        col: u8,
        /// First LED name.
        first: String,
        /// Second LED name.
        second: String,
    },
    /// An LED name appears twice.
    #[error("LED name `{0}` is used more than once")]
    DuplicateLed(String),
    /// A key width is zero, negative or not finite.
    #[error("key `{0}` has an invalid width")]
    BadWidth(String),
    /// A gap before a key is negative or not finite.
    #[error("key `{0}` has an invalid gap")]
    BadGap(String),
    /// An underglow position is listed twice.
    #[error("underglow {side:?} {index} is listed more than once")]
    DuplicateUnderglow {
        /// Strip.
        side: Side,
        /// Index along the strip.
        index: u8,
    },
    /// A hardware effect id is listed twice or is empty.
    #[error("hardware effect id `{0}` is empty or repeated")]
    BadEffectId(String),
    /// A display id is listed twice.
    #[error("display id `{0}` is repeated")]
    DuplicateDisplay(String),
}

impl DeviceDef {
    /// Check the definition for internal consistency.
    ///
    /// # Errors
    /// Returns the first problem found.
    pub fn validate(&self) -> Result<(), DefError> {
        if self.usb.is_empty() {
            return Err(DefError::NoUsbId(self.id.clone()));
        }
        let Matrix { rows, cols } = self.matrix;
        if rows == 0 || cols == 0 {
            return Err(DefError::EmptyMatrix);
        }
        if self.rows.len() > usize::from(rows) {
            return Err(DefError::RowCount {
                expected: usize::from(rows),
                found: self.rows.len(),
            });
        }

        let mut cells: HashMap<(u8, u8), &str> = HashMap::new();
        let mut names: HashSet<&str> = HashSet::new();
        for (row, key_row) in self.rows.iter().enumerate() {
            let row = u8::try_from(row).map_err(|_| DefError::EmptyMatrix)?;
            for key in &key_row.keys {
                if !(key.w.is_finite() && key.w > 0.0) {
                    return Err(DefError::BadWidth(key.label.clone()));
                }
                if !(key.gap.is_finite() && key.gap >= 0.0) {
                    return Err(DefError::BadGap(key.label.clone()));
                }
                register(
                    &mut cells,
                    &mut names,
                    &key.openrgb,
                    row,
                    key.col,
                    rows,
                    cols,
                )?;
            }
        }

        let mut strips: HashSet<(Side, u8)> = HashSet::new();
        for led in &self.underglow {
            if !strips.insert((led.side, led.index)) {
                return Err(DefError::DuplicateUnderglow {
                    side: led.side,
                    index: led.index,
                });
            }
            register(
                &mut cells,
                &mut names,
                &led.openrgb,
                led.row,
                led.col,
                rows,
                cols,
            )?;
        }

        let mut effects: HashSet<&str> = HashSet::new();
        for id in &self.hw_effects {
            if id.is_empty() || !effects.insert(id) {
                return Err(DefError::BadEffectId(id.clone()));
            }
        }

        let mut displays: HashSet<&str> = HashSet::new();
        for display in &self.displays {
            if !displays.insert(&display.id) {
                return Err(DefError::DuplicateDisplay(display.id.clone()));
            }
        }
        Ok(())
    }

    /// Every matrix cell in row-major order, `None` for gap cells. This is the
    /// order of the wire-protocol colour array, so it must be used (not a text
    /// listing that omits gaps) to build per-LED data. Entries outside the
    /// matrix are ignored; call [`DeviceDef::validate`] first.
    #[must_use]
    pub fn led_table(&self) -> Vec<Option<&str>> {
        let Matrix { rows, cols } = self.matrix;
        let mut table = vec![None; usize::from(rows) * usize::from(cols)];
        let keys = self.rows.iter().enumerate().flat_map(|(row, key_row)| {
            key_row
                .keys
                .iter()
                .map(move |key| (row, key.col, key.openrgb.as_str()))
        });
        let underglow = self
            .underglow
            .iter()
            .map(|led| (usize::from(led.row), led.col, led.openrgb.as_str()));
        for (row, col, name) in keys.chain(underglow) {
            if row < usize::from(rows) && col < cols {
                table[row * usize::from(cols) + usize::from(col)] = Some(name);
            }
        }
        table
    }

    /// Place every key in key units. Keys run left to right from x = 0, each
    /// after its own gap.
    pub fn key_rects(&self) -> impl Iterator<Item = KeyRect<'_>> {
        self.rows.iter().enumerate().flat_map(|(row, key_row)| {
            let mut x = 0.0_f32;
            key_row.keys.iter().map(move |key| {
                x += key.gap;
                let rect = KeyRect {
                    key,
                    row: u8::try_from(row).unwrap_or(u8::MAX),
                    x,
                    y: row as f32,
                    w: key.w,
                    h: 1.0,
                };
                x += key.w;
                rect
            })
        })
    }

    /// Width of the widest key row and the number of key rows, in key units.
    #[must_use]
    pub fn layout_extent(&self) -> (f32, f32) {
        let width = self
            .rows
            .iter()
            .map(|row| row.keys.iter().map(|key| key.gap + key.w).sum::<f32>())
            .fold(0.0, f32::max);
        (width, self.rows.len() as f32)
    }
}

fn register<'a>(
    cells: &mut HashMap<(u8, u8), &'a str>,
    names: &mut HashSet<&'a str>,
    led: &'a str,
    row: u8,
    col: u8,
    rows: u8,
    cols: u8,
) -> Result<(), DefError> {
    if row >= rows || col >= cols {
        return Err(DefError::OutOfMatrix {
            name: led.to_owned(),
            row,
            col,
            rows,
            cols,
        });
    }
    if let Some(first) = cells.insert((row, col), led) {
        return Err(DefError::CellCollision {
            row,
            col,
            first: first.to_owned(),
            second: led.to_owned(),
        });
    }
    if !names.insert(led) {
        return Err(DefError::DuplicateLed(led.to_owned()));
    }
    Ok(())
}
