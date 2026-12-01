// SPDX-License-Identifier: GPL-2.0-or-later
//! Design tokens that do not depend on the theme colours.
//!
//! Spacing follows a 4 px grid. The type scale has four sizes at a ratio of
//! about 1.125 (a dense-tool scale): 12, 14, 16, 20.

/// Spacing steps in points. Always use these, never a literal.
pub mod space {
    /// 4.
    pub const XS: f32 = 4.0;
    /// 8.
    pub const SM: f32 = 8.0;
    /// 12.
    pub const MD: f32 = 12.0;
    /// 16.
    pub const LG: f32 = 16.0;
    /// 24.
    pub const XL: f32 = 24.0;
    /// 32.
    pub const XXL: f32 = 32.0;
}

/// Corner radii in points.
pub mod radius {
    /// Buttons, inputs, chips.
    pub const CONTROL: u8 = 6;
    /// Cards and panels.
    pub const CARD: u8 = 10;
}

/// Font sizes in points.
pub mod size {
    /// Captions, hints, units.
    pub const CAPTION: f32 = 12.0;
    /// Body text and controls.
    pub const BODY: f32 = 14.0;
    /// Section headings.
    pub const SUBTITLE: f32 = 16.0;
    /// Screen titles.
    pub const TITLE: f32 = 20.0;
}

/// Minimum window size the layout is designed for.
pub const MIN_WINDOW: [f32; 2] = [960.0, 640.0];
