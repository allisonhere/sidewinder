// SPDX-License-Identifier: GPL-2.0-or-later
use sidewinder_core::{DeviceDef, Side};

/// What a physical LED is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedKind {
    /// A key's backlight.
    Key {
        /// The keycap label, for example `Esc`.
        label: String,
    },
    /// An edge LED.
    Underglow {
        /// Which strip.
        side: Side,
        /// Index along the strip.
        index: u8,
    },
}

/// One LED and where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Led {
    /// Key or underglow.
    pub kind: LedKind,
    /// Matrix row.
    pub row: u8,
    /// Matrix column.
    pub col: u8,
    /// Horizontal position, 0 (left edge) to 1 (right edge).
    pub x: f32,
    /// Vertical position, 0 (top) to 1 (bottom).
    pub y: f32,
}

/// The LED matrix of one keyboard as the engine sees it: every cell in wire
/// order, gaps included, so a frame can be sent as is.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    rows: u8,
    cols: u8,
    cells: Vec<Option<Led>>,
}

impl Layout {
    /// Build the layout from a device definition. Key positions are physical.
    /// Underglow positions come from their matrix cell, because their real
    /// placement is not known.
    #[must_use]
    pub fn from_device(device: &DeviceDef) -> Self {
        let (rows, cols) = (device.matrix.rows, device.matrix.cols);
        let mut cells: Vec<Option<Led>> = vec![None; usize::from(rows) * usize::from(cols)];
        let (extent_w, _) = device.layout_extent();
        let slot = |row: u8, col: u8| usize::from(row) * usize::from(cols) + usize::from(col);
        for rect in device.key_rects() {
            cells[slot(rect.row, rect.key.col)] = Some(Led {
                kind: LedKind::Key {
                    label: rect.key.label.clone(),
                },
                row: rect.row,
                col: rect.key.col,
                x: (rect.x + rect.w / 2.0) / extent_w,
                y: (f32::from(rect.row) + 0.5) / f32::from(rows),
            });
        }
        for led in &device.underglow {
            cells[slot(led.row, led.col)] = Some(Led {
                kind: LedKind::Underglow {
                    side: led.side,
                    index: led.index,
                },
                row: led.row,
                col: led.col,
                x: (f32::from(led.col) + 0.5) / f32::from(cols),
                y: (f32::from(led.row) + 0.5) / f32::from(rows),
            });
        }
        Self { rows, cols, cells }
    }

    /// Matrix rows.
    #[must_use]
    pub fn rows(&self) -> u8 {
        self.rows
    }

    /// Matrix columns.
    #[must_use]
    pub fn cols(&self) -> u8 {
        self.cols
    }

    /// Number of cells, gaps included.
    #[must_use]
    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }

    /// The cell index of a matrix position (row-major).
    #[must_use]
    pub fn index(&self, row: u8, col: u8) -> usize {
        usize::from(row) * usize::from(self.cols) + usize::from(col)
    }

    /// The LED at a cell index, `None` for a gap.
    #[must_use]
    pub fn led(&self, index: usize) -> Option<&Led> {
        self.cells.get(index).and_then(Option::as_ref)
    }

    /// Every real LED with its cell index.
    pub fn leds(&self) -> impl Iterator<Item = (usize, &Led)> {
        self.cells
            .iter()
            .enumerate()
            .filter_map(|(i, cell)| cell.as_ref().map(|led| (i, led)))
    }

    /// Number of real LEDs.
    #[must_use]
    pub fn led_count(&self) -> usize {
        self.leds().count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout::from_device(sidewinder_devices::builtin().first().unwrap())
    }

    #[test]
    fn it_matches_the_live_matrix_cell_for_cell() {
        let layout = layout();
        assert_eq!(
            (layout.rows(), layout.cols(), layout.cell_count()),
            (6, 18, 108)
        );
        // 81 keys + 18 underglow LEDs; the other 9 cells are gaps.
        assert_eq!(layout.led_count(), 99);
        assert!(
            layout.led(layout.index(1, 14)).is_none(),
            "the gap before Backspace"
        );
        assert!(matches!(
            layout.led(layout.index(0, 1)).map(|l| &l.kind),
            Some(LedKind::Key { label }) if label == "Esc"
        ));
    }

    #[test]
    fn positions_are_normalised_and_ordered() {
        let layout = layout();
        for (_, led) in layout.leds() {
            assert!(
                (0.0..=1.0).contains(&led.x) && (0.0..=1.0).contains(&led.y),
                "{led:?}"
            );
        }
        let x = |row, col| layout.led(layout.index(row, col)).unwrap().x;
        assert!(x(0, 1) < x(0, 2), "Esc is left of F1");
        assert!(x(5, 3) < x(5, 7), "Alt is left of Space");
    }
}
