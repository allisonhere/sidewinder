// SPDX-License-Identifier: GPL-2.0-or-later
//! The link to `sidewinderd`.
//!
//! Requests run on a worker thread so a slow keyboard never freezes the
//! window; answers come back through a channel and wake the UI. Nothing here
//! talks to the keyboard by itself: [`Service::status`] only asks the daemon
//! what it knows, and a lighting request leaves only when the app calls
//! [`Service::apply`].

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use egui::Context;
use sidewinder_ipc::{OverridesWire, ProfileWire, Request, Response, SettingsWire, StatusWire};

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
    /// The saved profiles and the id of the one on the keyboard, or why they
    /// could not be read.
    Profiles(Result<(Vec<ProfileWire>, Option<String>), String>),
    /// The outcome of saving a profile: the daemon's sentence on failure.
    ProfileSaved(Result<(), String>),
    /// The outcome of deleting a profile: the daemon's sentence on failure.
    ProfileDeleted(Result<(), String>),
    /// The outcome of sending a saved profile to the keyboard: the effect now
    /// showing, or why it failed.
    ProfileApplied(Result<String, String>),
}

/// A running link.
pub struct Service {
    jobs: Sender<Request>,
    events: Receiver<Event>,
    /// Requests sent whose answer has not been polled yet.
    outstanding: Cell<usize>,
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
                let timeout = if matches!(
                    request,
                    Request::Apply { .. } | Request::ApplyProfile { .. }
                ) {
                    SLOW
                } else {
                    QUICK
                };
                let answer = sidewinder_ipc::request(&socket, &request, timeout);
                let event = match request {
                    Request::Status => Event::Status(match answer {
                        Ok(Response::Status(status)) => Ok(status),
                        Ok(other) => Err(unexpected(&other)),
                        Err(e) => Err(unreachable_text(&e)),
                    }),
                    Request::Profiles => Event::Profiles(match answer {
                        Ok(Response::Profiles { profiles, active }) => Ok((profiles, active)),
                        Ok(other) => Err(failure(&other)),
                        Err(e) => Err(unreachable_text(&e)),
                    }),
                    Request::SaveProfile { .. } => Event::ProfileSaved(done(answer)),
                    Request::DeleteProfile { .. } => Event::ProfileDeleted(done(answer)),
                    Request::ApplyProfile { .. } => Event::ProfileApplied(applied(answer)),
                    Request::Apply { .. } => Event::Applied(applied(answer)),
                };
                if reply.send(event).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self {
            jobs,
            events,
            outstanding: Cell::new(0),
        }
    }

    /// Queue a request; answers arrive in the order requests were sent.
    fn send(&self, request: Request) {
        self.outstanding.set(self.outstanding.get() + 1);
        // The worker only ends with the app, so a send error cannot happen
        // while the app is running.
        let _ = self.jobs.send(request);
    }

    /// Ask for the daemon's status. Sends nothing to the keyboard.
    pub fn status(&self) {
        self.send(Request::Status);
    }

    /// Send settings to the keyboard.
    pub fn apply(&self, settings: SettingsWire, overrides: OverridesWire) {
        self.send(Request::Apply {
            settings,
            overrides,
        });
    }

    /// Ask for the saved profiles. Sends nothing to the keyboard.
    pub fn profiles(&self) {
        self.send(Request::Profiles);
    }

    /// Store a profile in the daemon, replacing the one with the same id.
    pub fn save_profile(&self, profile: ProfileWire) {
        self.send(Request::SaveProfile { profile });
    }

    /// Delete the profile with this id.
    pub fn delete_profile(&self, profile: String) {
        self.send(Request::DeleteProfile { profile });
    }

    /// Send the saved profile with this id to the keyboard, so the daemon
    /// marks it active.
    pub fn apply_profile(&self, profile: String) {
        self.send(Request::ApplyProfile { profile });
    }

    /// Whether every request has been answered and polled.
    #[must_use]
    pub fn idle(&self) -> bool {
        self.outstanding.get() == 0
    }

    /// Answers that arrived since the last call.
    pub fn poll(&self) -> Vec<Event> {
        let events: Vec<Event> = self.events.try_iter().collect();
        self.outstanding
            .set(self.outstanding.get().saturating_sub(events.len()));
        events
    }
}

/// The daemon's answer to an apply: the effect now showing, or why not.
fn applied(answer: std::io::Result<Response>) -> Result<String, String> {
    match answer {
        Ok(Response::Applied { effect }) => Ok(effect),
        Ok(other) => Err(failure(&other)),
        Err(e) => Err(unreachable_text(&e)),
    }
}

/// The daemon's answer to a profile change: done, or why not.
fn done(answer: std::io::Result<Response>) -> Result<(), String> {
    match answer {
        Ok(Response::Done) => Ok(()),
        Ok(other) => Err(failure(&other)),
        Err(e) => Err(unreachable_text(&e)),
    }
}

/// The sentence for an answer that is not the one asked for.
fn failure(response: &Response) -> String {
    match response {
        Response::Error { message, .. } => message.clone(),
        other => unexpected(other),
    }
}

fn unexpected(response: &Response) -> String {
    format!("The keyboard service gave an unexpected answer: {response:?}")
}

fn unreachable_text(error: &std::io::Error) -> String {
    format!("Can't reach the keyboard service ({error}).")
}
