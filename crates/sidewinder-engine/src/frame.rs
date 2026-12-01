// SPDX-License-Identifier: GPL-2.0-or-later
use sidewinder_core::Rgb;

use crate::colour::scale;
use crate::layout::Layout;

/// One colour per matrix cell in wire order. Gap cells stay black and are
/// ignored by consumers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    cells: Vec<Rgb>,
}

impl Frame {
    /// An all-black frame for a layout.
    #[must_use]
    pub fn new(layout: &Layout) -> Self {
        Self {
            cells: vec![Rgb::BLACK; layout.cell_count()],
        }
    }

    /// Colour of the cell at `index`.
    #[must_use]
    pub fn get(&self, index: usize) -> Rgb {
        self.cells[index]
    }

    /// Set the colour of the cell at `index`.
    pub fn set(&mut self, index: usize, colour: Rgb) {
        self.cells[index] = colour;
    }

    /// All cells in wire order.
    #[must_use]
    pub fn cells(&self) -> &[Rgb] {
        &self.cells
    }

    /// A copy with every cell scaled, for software effects that carry their own
    /// brightness.
    #[must_use]
    pub fn scaled(&self, factor: f32) -> Self {
        Self {
            cells: self.cells.iter().map(|&c| scale(c, factor)).collect(),
        }
    }
}
