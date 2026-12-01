// SPDX-License-Identifier: GPL-2.0-or-later
//! The sidewinder daemon.
//!
//! It owns the keyboard: it applies settings through a [`Backend`], streams
//! software effects frame by frame, keeps the saved profiles, and answers
//! requests on a unix socket. It never sends lighting by itself: after a start
//! the keyboard shows whatever it showed before until a client asks for
//! something, and every request passes the engine's safety rules first.
//!
//! [`Backend`]: sidewinder_backend::Backend

mod daemon;
mod dry_run;
mod server;
mod watch;

pub use daemon::{Daemon, Options, Persistence, Presence, Recovery, ServerControl};
pub use dry_run::DryRun;
pub use server::{bind, serve};
pub use watch::{Kind, Settle, Source, UdevParser, Watcher, is_resume_signal, razer_usb_change};
