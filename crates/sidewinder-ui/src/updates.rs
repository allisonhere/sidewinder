// SPDX-License-Identifier: GPL-2.0-or-later
//! Looking for a new release and installing it.
//!
//! The work runs on a worker thread so a slow network never freezes the window;
//! answers come back through a channel and wake the UI. Nothing here talks to the
//! keyboard. Tests build [`Updates::off`], which never touches the network.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use egui::Context;
use sidewinder_update::{CURRENT, InstallKind, Release, Updater, install_kind};

/// Seconds after the window opens before the first automatic check.
const FIRST_CHECK_AFTER: f64 = 8.0;
/// Seconds between automatic checks while the window stays open.
const CHECK_EVERY: f64 = 24.0 * 60.0 * 60.0;

/// What the updater knows.
#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// No check has run yet.
    Idle,
    /// Asking for the newest release.
    Checking,
    /// The newest release is not newer than this build.
    UpToDate,
    /// A newer release exists.
    Available(Release),
    /// A check or an install failed; the text says why.
    Failed(String),
    /// Downloading and installing this release.
    Installing(Release),
    /// This release is installed; the window still runs the old code.
    Installed(Release),
}

impl Status {
    /// One sentence for the user.
    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::Idle => "Not checked yet.".to_owned(),
            Self::Checking => "Checking\u{2026}".to_owned(),
            Self::UpToDate => "You have the newest version.".to_owned(),
            Self::Available(release) => format!("Version {} is available.", release.version),
            Self::Failed(why) => format!("Could not update: {why}"),
            Self::Installing(release) => format!("Installing {}\u{2026}", release.version),
            Self::Installed(release) => {
                format!(
                    "Installed {}. Reopen Sidewinder to use it.",
                    release.version
                )
            }
        }
    }
}

enum Job {
    Check,
    Install(Release),
}

enum Answer {
    Checked(Result<Option<Release>, String>),
    Installed(Result<(), String>),
}

/// The update state of the window.
pub struct Updates {
    link: Option<(Sender<Job>, Receiver<Answer>)>,
    /// What the last check or install found.
    pub status: Status,
    /// Whether the window checks by itself, once a day.
    pub automatic: bool,
    kind: InstallKind,
    next_check: f64,
}

impl Updates {
    /// An updater that never contacts the network, for tests.
    #[must_use]
    pub fn off() -> Self {
        Self {
            link: None,
            status: Status::Idle,
            automatic: false,
            kind: InstallKind::Source,
            next_check: f64::INFINITY,
        }
    }

    /// The real updater. Nothing is requested until a check is due or asked for.
    #[must_use]
    pub fn start(ctx: &Context) -> Self {
        let (jobs, queue) = mpsc::channel::<Job>();
        let (reply, answers) = mpsc::channel::<Answer>();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let updater = Updater::github();
            let current = semver::Version::parse(CURRENT).expect("the crate version is semver");
            // Ends when the window drops its sender.
            while let Ok(job) = queue.recv() {
                let answer = match job {
                    Job::Check => {
                        Answer::Checked(updater.check(&current).map_err(|e| e.to_string()))
                    }
                    Job::Install(release) => {
                        Answer::Installed(updater.install(&release).map_err(|e| e.to_string()))
                    }
                };
                if reply.send(answer).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self {
            link: Some((jobs, answers)),
            status: Status::Idle,
            automatic: true,
            kind: install_kind(),
            next_check: FIRST_CHECK_AFTER,
        }
    }

    /// How this copy was installed, which decides whether it can update itself.
    #[must_use]
    pub fn kind(&self) -> InstallKind {
        self.kind
    }

    /// Whether a release is waiting to be installed or was just installed.
    #[must_use]
    pub fn news(&self) -> Option<&Release> {
        match &self.status {
            Status::Available(release) | Status::Installed(release) => Some(release),
            _ => None,
        }
    }

    /// Whether there is something to read or do: a release to install, an
    /// install running or done, or a failure.
    #[must_use]
    pub fn needs_attention(&self) -> bool {
        matches!(
            self.status,
            Status::Available(_) | Status::Installing(_) | Status::Installed(_) | Status::Failed(_)
        )
    }

    /// Whether a check or an install is running.
    #[must_use]
    pub fn busy(&self) -> bool {
        matches!(self.status, Status::Checking | Status::Installing(_))
    }

    /// Ask for the newest release now.
    pub fn check_now(&mut self, now: f64) {
        if self.busy() {
            return;
        }
        if let Some((jobs, _)) = &self.link {
            self.status = Status::Checking;
            self.next_check = now + CHECK_EVERY;
            // The worker only ends with the window.
            let _ = jobs.send(Job::Check);
        }
    }

    /// Download and install the release that is waiting.
    pub fn install(&mut self) {
        let Status::Available(release) = &self.status else {
            return;
        };
        if self.kind != InstallKind::User {
            return;
        }
        let release = release.clone();
        if let Some((jobs, _)) = &self.link {
            let _ = jobs.send(Job::Install(release.clone()));
            self.status = Status::Installing(release);
        }
    }

    /// Take in answers and start the automatic check when it is due. Call once
    /// per frame with the current time in seconds.
    pub fn poll(&mut self, now: f64) {
        let answers: Vec<Answer> = self
            .link
            .as_ref()
            .map(|(_, answers)| answers.try_iter().collect())
            .unwrap_or_default();
        for answer in answers {
            self.status = match (answer, std::mem::replace(&mut self.status, Status::Idle)) {
                (Answer::Checked(Ok(Some(release))), _) => Status::Available(release),
                (Answer::Checked(Ok(None)), _) => Status::UpToDate,
                (Answer::Checked(Err(why)), _) | (Answer::Installed(Err(why)), _) => {
                    Status::Failed(why)
                }
                (Answer::Installed(Ok(())), Status::Installing(release)) => {
                    Status::Installed(release)
                }
                (Answer::Installed(Ok(())), other) => other,
            };
        }
        if self.automatic
            && !self.busy()
            && !matches!(self.status, Status::Installed(_))
            && now >= self.next_check
        {
            self.check_now(now);
        }
    }
}

/// The version of this build.
#[must_use]
pub fn current_version() -> &'static str {
    CURRENT
}
