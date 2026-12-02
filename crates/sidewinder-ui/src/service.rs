// SPDX-License-Identifier: GPL-2.0-or-later
//! The link to `sidewinderd`.
//!
//! Requests run on a worker thread so a slow keyboard never freezes the
//! window; answers come back through a channel and wake the UI. Nothing here
//! talks to the keyboard by itself: [`Service::status`] only asks the daemon
//! what it knows, and a lighting request leaves only when the app calls
//! [`Service::apply`].

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use egui::Context;
use sidewinder_ipc::{OverridesWire, Request, Response, SettingsWire, StatusWire};

/// How long a status or profile request may take.
const QUICK: Duration = Duration::from_secs(5);
/// How long an apply may take: the daemon may start OpenRGB and wait for it.
const SLOW: Duration = Duration::from_secs(25);
/// How often the app asks the daemon for its status.
pub const STATUS_EVERY: Duration = Duration::from_secs(3);

/// What the app knows about the daemon.
#[derive(Debug, Clone, PartialEq)]
pub enum Connection {
    /// No answer yet.
    Connecting,
    /// The daemon did not answer. The text says why.
    Offline(String),
    /// The daemon answered.
    Online(Box<StatusWire>),
}

impl Connection {
    /// Whether the daemon answered and sees the keyboard.
    #[must_use]
    pub fn keyboard_found(&self) -> bool {
        matches!(self, Self::Online(status) if status.device.as_ref().is_some_and(|d| d.connected))
    }
}

/// An answer to one request, tagged with what was asked.
#[derive(Debug)]
pub enum Event {
    /// The daemon's status.
    Status(Result<StatusWire, String>),
    /// The outcome of an apply: the effect now showing, or why it failed.
    Applied(Result<String, String>),
}

/// A running link.
pub struct Service {
    jobs: Sender<Request>,
    events: Receiver<Event>,
}

impl Service {
    /// Start the worker for the daemon at `socket`.
    #[must_use]
    pub fn start(ctx: &Context, socket: PathBuf) -> Self {
        let (jobs, queue) = mpsc::channel::<Request>();
        let (reply, events) = mpsc::channel::<Event>();
        let ctx = ctx.clone();
        thread::spawn(move || {
            // Ends when the app drops its sender.
            while let Ok(request) = queue.recv() {
                let timeout = if matches!(request, Request::Apply { .. }) {
                    SLOW
                } else {
                    QUICK
                };
                let answer = sidewinder_ipc::request(&socket, &request, timeout);
                let event = match (&request, answer) {
                    (Request::Status, answer) => Event::Status(match answer {
                        Ok(Response::Status(status)) => Ok(status),
                        Ok(other) => Err(unexpected(&other)),
                        Err(e) => Err(unreachable_text(&e)),
                    }),
                    (_, answer) => Event::Applied(match answer {
                        Ok(Response::Applied { effect }) => Ok(effect),
                        Ok(Response::Error { message, .. }) => Err(message),
                        Ok(other) => Err(unexpected(&other)),
                        Err(e) => Err(unreachable_text(&e)),
                    }),
                };
                if reply.send(event).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self { jobs, events }
    }

    /// Ask for the daemon's status. Sends nothing to the keyboard.
    pub fn status(&self) {
        // The worker only ends with the app, so a send error cannot happen
        // while the app is running.
        let _ = self.jobs.send(Request::Status);
    }

    /// Send settings to the keyboard.
    pub fn apply(&self, settings: SettingsWire, overrides: OverridesWire) {
        let _ = self.jobs.send(Request::Apply {
            settings,
            overrides,
        });
    }

    /// Answers that arrived since the last call.
    pub fn poll(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }
}

fn unexpected(response: &Response) -> String {
    format!("The keyboard service gave an unexpected answer: {response:?}")
}

fn unreachable_text(error: &std::io::Error) -> String {
    format!("Can't reach the keyboard service ({error}).")
}
