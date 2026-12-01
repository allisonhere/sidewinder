// SPDX-License-Identifier: GPL-2.0-or-later
//! The lighting engine: what each effect looks like, how a frame is composed
//! from an effect plus per-LED overrides, and the safety rules every frame and
//! setting must pass before it may reach a keyboard.
//!
//! Everything here is pure: effects are functions of `(parameters, time,
//! layout)`. The UI renders them for its live preview and the daemon will run
//! the same code, so what you see is what the keyboard does.

mod colour;
mod compose;
mod effect;
pub mod effects;
mod frame;
mod layout;
mod params;
mod safety;

pub use colour::{hsv, lerp, scale};
pub use compose::{Overrides, Settings, compose};
pub use effect::{Effect, EffectId, Kind, RenderContext, all, find};
pub use frame::Frame;
pub use layout::{Layout, Led, LedKind};
pub use params::{ChoiceOption, ParamKind, ParamSpec, Params, Value};
pub use safety::{DARK_THRESHOLD, MIN_BRIGHTNESS, Violation, check, is_dark, sanitize};
