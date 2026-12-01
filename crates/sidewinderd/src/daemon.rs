// SPDX-License-Identifier: GPL-2.0-or-later
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use sidewinder_backend::{Backend, BackendError};
use sidewinder_core::DeviceDef;
use sidewinder_engine::{Frame, Kind, Layout, Overrides, Settings, check, compose, is_dark};
use sidewinder_ipc::{
    DeviceStatus, ErrorCode, OverridesWire, ProfileWire, Request, Response, SettingsWire,
    StatusWire, VERSION,
};
use sidewinder_profiles::{Collection, Profile, Store, StoreError};

/// Tunables that tests and packaging may change.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Time between frames of a software effect. About 14 frames a second keeps
    /// the USB bus and the CPU quiet, which is what the Node daemon did.
    pub frame_interval: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            frame_interval: Duration::from_millis(70),
        }
    }
}

/// Where profile changes go.
#[derive(Debug)]
pub enum Persistence {
    /// Nowhere; changes last until the daemon stops.
    Memory,
    /// A profile file.
    Disk(Store),
    /// The profile file exists but cannot be read. The built-in profiles can be
    /// applied, but nothing is written, so the file stays recoverable.
    Locked(String),
}

impl Persistence {
    /// Open the profile store. A missing file starts from the legacy store of
    /// the Node app when there is one, else from the built-in profiles; nothing
    /// is written until a profile changes.
    #[must_use]
    pub fn open(store: Store, legacy: Option<&Path>) -> (Self, Collection) {
        match store.load() {
            Ok(collection) => {
                let imported = if store.path().exists() {
                    None
                } else {
                    legacy.and_then(|path| sidewinder_profiles::import_legacy(path).ok())
                };
                (Self::Disk(store), imported.unwrap_or(collection))
            }
            Err(error) => {
                let reason = error.to_string();
                eprintln!(
                    "sidewinderd: {reason}; using the built-in profiles and leaving the file alone"
                );
                (Self::Locked(reason), Collection::seeded())
            }
        }
    }

    fn save(&self, collection: &Collection) -> Result<(), StoreError> {
        match self {
            Self::Memory => Ok(()),
            Self::Disk(store) => store.save(collection),
            Self::Locked(reason) => Err(StoreError::Invalid(format!(
                "the profile file is damaged and was left untouched: {reason}"
            ))),
        }
    }
}

/// What status reports; readable while an apply is in flight.
#[derive(Default)]
struct Shared {
    applied: Option<SettingsWire>,
    active_profile: Option<String>,
    streaming: Option<String>,
    connected: bool,
}

/// State touched by one request at a time.
struct Ops {
    profiles: Collection,
    persistence: Persistence,
    runner: Option<Runner>,
}

/// The daemon: one keyboard, one backend.
pub struct Daemon {
    device: &'static DeviceDef,
    layout: Arc<Layout>,
    backend: Arc<Mutex<Box<dyn Backend>>>,
    shared: Arc<Mutex<Shared>>,
    ops: Mutex<Ops>,
    options: Options,
}

impl Daemon {
    /// A daemon for `device`. Makes no backend call: nothing is sent to the
    /// keyboard until a request asks.
    #[must_use]
    pub fn new(
        device: &'static DeviceDef,
        backend: Box<dyn Backend>,
        profiles: Collection,
        persistence: Persistence,
        options: Options,
    ) -> Self {
        Self {
            device,
            layout: Arc::new(Layout::from_device(device)),
            backend: Arc::new(Mutex::new(backend)),
            shared: Arc::new(Mutex::new(Shared::default())),
            ops: Mutex::new(Ops {
                profiles,
                persistence,
                runner: None,
            }),
            options,
        }
    }

    /// Stop streaming. The keyboard keeps showing the last frame.
    pub fn shutdown(&self) {
        if let Some(runner) = lock(&self.ops).runner.take() {
            runner.stop();
        }
        lock(&self.shared).streaming = None;
    }

    /// Answer one request.
    pub fn handle(&self, request: Request) -> Response {
        match request {
            Request::Status => Response::Status(self.status()),
            Request::Apply {
                settings,
                overrides,
            } => {
                let mut ops = lock(&self.ops);
                let applied = parse(&settings, &overrides).and_then(|(settings, overrides)| {
                    self.apply(&mut ops, &settings, &overrides, None)
                });
                match applied {
                    Ok(effect) => Response::Applied { effect },
                    Err(failure) => failure.into(),
                }
            }
            Request::Profiles => {
                let ops = lock(&self.ops);
                Response::Profiles {
                    profiles: ops.profiles.to_wire(),
                    active: ops.profiles.active.clone(),
                }
            }
            Request::ApplyProfile { profile } => {
                let mut ops = lock(&self.ops);
                self.apply_profile(&mut ops, &profile)
                    .map_or_else(Response::from, |effect| Response::Applied { effect })
            }
            Request::SaveProfile { profile } => {
                let mut ops = lock(&self.ops);
                change_profiles(&mut ops, |collection| {
                    collection.upsert(parse_profile(&profile)?)
                })
            }
            Request::DeleteProfile { profile } => {
                let mut ops = lock(&self.ops);
                change_profiles(&mut ops, |collection| collection.remove(&profile))
            }
        }
    }

    fn status(&self) -> StatusWire {
        // A read-only look at the backend, skipped while an apply holds it.
        let seen = match self.backend.try_lock() {
            Ok(mut backend) => Some(backend.detect(self.device).is_ok()),
            Err(_) => None,
        };
        let mut shared = lock(&self.shared);
        if let Some(connected) = seen {
            shared.connected = connected;
        }
        StatusWire {
            version: VERSION,
            device: Some(DeviceStatus {
                id: self.device.id.clone(),
                name: self.device.name.clone(),
                connected: shared.connected,
            }),
            streaming: shared.streaming.clone(),
            last_applied: shared.applied.clone(),
            active_profile: shared.active_profile.clone(),
        }
    }

    fn apply_profile(&self, ops: &mut Ops, key: &str) -> Result<String, Failure> {
        let profile = ops.profiles.find(key).cloned().ok_or_else(|| {
            error(
                ErrorCode::NotFound,
                format!("There is no profile called \u{201c}{key}\u{201d}."),
            )
        })?;
        let effect = self.apply(
            ops,
            &profile.settings,
            &profile.overrides,
            Some(&profile.id),
        )?;
        ops.profiles.active = Some(profile.id.clone());
        if let Err(e) = ops.persistence.save(&ops.profiles) {
            // The keyboard already changed; losing the "active" marker is not worth failing for.
            eprintln!("sidewinderd: could not remember the active profile: {e}");
        }
        Ok(effect)
    }

    /// Check, then send. Returns the effect id now showing.
    fn apply(
        &self,
        ops: &mut Ops,
        settings: &Settings,
        overrides: &Overrides,
        profile: Option<&str>,
    ) -> Result<String, Failure> {
        check(settings, overrides).map_err(|v| error(ErrorCode::Safety, v.to_string()))?;
        let effect = settings.effect.effect();
        let streamed = effect.kind() == Kind::Software
            || effect.accepts_key_overrides()
            || (effect.accepts_underglow_overrides() && !overrides.underglow.is_empty());

        // A dark first frame is refused before anything changes.
        let first = if streamed {
            let full = compose(settings, overrides, &self.layout, 0.0);
            if is_dark(&full, &self.layout, settings.brightness) {
                return Err(error(
                    ErrorCode::Safety,
                    "These colours would leave the keyboard almost dark at this brightness."
                        .to_owned(),
                ));
            }
            Some(full.scaled(f32::from(settings.brightness) / 100.0))
        } else {
            None
        };

        // The new command must not race a running stream.
        if let Some(runner) = ops.runner.take() {
            runner.stop();
            lock(&self.shared).streaming = None;
        }

        let sent = match &first {
            Some(frame) => lock(&self.backend).send_frame(self.device, frame),
            None => lock(&self.backend).apply_firmware(self.device, settings),
        };
        if let Err(e) = sent {
            lock(&self.shared).connected = !matches!(e, BackendError::NotFound(_));
            return Err(error(ErrorCode::Backend, e.to_string()));
        }

        let mut shared = lock(&self.shared);
        shared.connected = true;
        shared.applied = Some(SettingsWire::from_settings(settings));
        shared.active_profile = profile.map(str::to_owned);
        if streamed && effect.animated() {
            ops.runner = Some(Runner::start(
                Stream {
                    device: self.device,
                    layout: Arc::clone(&self.layout),
                    backend: Arc::clone(&self.backend),
                    shared: Arc::clone(&self.shared),
                    settings: settings.clone(),
                    overrides: overrides.clone(),
                },
                self.options.frame_interval,
            ));
            shared.streaming = Some(settings.effect.as_str().to_owned());
        }
        Ok(settings.effect.as_str().to_owned())
    }
}

/// Everything the streaming thread needs.
struct Stream {
    device: &'static DeviceDef,
    layout: Arc<Layout>,
    backend: Arc<Mutex<Box<dyn Backend>>>,
    shared: Arc<Mutex<Shared>>,
    settings: Settings,
    overrides: Overrides,
}

impl Stream {
    fn frame(&self, time: f32) -> Option<Frame> {
        let full = compose(&self.settings, &self.overrides, &self.layout, time);
        // A frame that would leave the board dark is skipped, never sent.
        if is_dark(&full, &self.layout, self.settings.brightness) {
            return None;
        }
        Some(full.scaled(f32::from(self.settings.brightness) / 100.0))
    }
}

/// A running software effect.
struct Runner {
    stop: Sender<()>,
    handle: JoinHandle<()>,
}

impl Runner {
    fn start(stream: Stream, interval: Duration) -> Self {
        let (stop, wake) = mpsc::channel::<()>();
        let handle = thread::spawn(move || {
            let started = Instant::now();
            loop {
                let tick = Instant::now();
                if let Some(frame) = stream.frame(started.elapsed().as_secs_f32()) {
                    let sent = lock(&stream.backend).send_frame(stream.device, &frame);
                    if let Err(e) = sent {
                        eprintln!("sidewinderd: streaming stopped: {e}");
                        let mut shared = lock(&stream.shared);
                        shared.streaming = None;
                        shared.connected = !matches!(e, BackendError::NotFound(_));
                        break;
                    }
                }
                match wake.recv_timeout(interval.saturating_sub(tick.elapsed())) {
                    Err(RecvTimeoutError::Timeout) => {}
                    Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });
        Self { stop, handle }
    }

    fn stop(self) {
        // A send error only means the thread already ended.
        let _ = self.stop.send(());
        let _ = self.handle.join();
    }
}

fn parse(
    settings: &SettingsWire,
    overrides: &OverridesWire,
) -> Result<(Settings, Overrides), Failure> {
    let settings = settings
        .into_settings()
        .map_err(|e| error(ErrorCode::Invalid, e.to_string()))?;
    let overrides = overrides
        .into_overrides()
        .map_err(|e| error(ErrorCode::Invalid, e.to_string()))?;
    Ok((settings, overrides))
}

fn parse_profile(wire: &ProfileWire) -> Result<Profile, StoreError> {
    let settings = wire
        .settings
        .into_settings()
        .map_err(|e| StoreError::Invalid(e.to_string()))?;
    let overrides = wire
        .overrides
        .into_overrides()
        .map_err(|e| StoreError::Invalid(e.to_string()))?;
    Ok(Profile {
        id: wire.id.clone(),
        name: wire.name.clone(),
        settings,
        overrides,
    })
}

/// Apply a change to a copy of the profiles, store it, and only then keep it.
fn change_profiles(
    ops: &mut Ops,
    change: impl FnOnce(&mut Collection) -> Result<(), StoreError>,
) -> Response {
    let mut next = ops.profiles.clone();
    let outcome = change(&mut next).and_then(|()| ops.persistence.save(&next));
    match outcome {
        Ok(()) => {
            ops.profiles = next;
            Response::Done
        }
        Err(e) => {
            let code = if matches!(e, StoreError::Io(_) | StoreError::Corrupt { .. })
                || matches!(ops.persistence, Persistence::Locked(_))
            {
                ErrorCode::Storage
            } else {
                ErrorCode::Invalid
            };
            error(code, e.to_string()).into()
        }
    }
}

/// A request that could not be carried out, kept small so it can travel in `Err`.
struct Failure {
    code: ErrorCode,
    message: String,
}

impl From<Failure> for Response {
    fn from(failure: Failure) -> Self {
        Self::Error {
            code: failure.code,
            message: failure.message,
        }
    }
}

fn error(code: ErrorCode, message: String) -> Failure {
    Failure { code, message }
}

/// Lock, treating a poisoned mutex as usable: a panicked request must not take
/// the daemon's other requests down with it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
