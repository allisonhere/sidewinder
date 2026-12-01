// SPDX-License-Identifier: GPL-2.0-or-later
//! One module per screen.

pub mod device;
pub mod lightbar;
pub mod lighting;
pub mod matrix;
pub mod placeholder;
pub mod profiles;

/// What a screen reports back to the shell after drawing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The content is taller than the window, so the page scrolls. Screens are
    /// meant to fit without scrolling at common desktop sizes.
    pub overflows: bool,
    /// The user asked to send the current document to the keyboard now.
    pub apply: bool,
}
