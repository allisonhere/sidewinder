// SPDX-License-Identifier: GPL-2.0-or-later
//! Native egui front end for sidewinder.

mod app;
pub mod model;
pub mod preview;
pub mod screens;
pub mod service;
pub mod state;
pub mod theme;
pub mod updates;
pub mod widgets;

pub use app::{App, Screen};
