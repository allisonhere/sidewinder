// SPDX-License-Identifier: GPL-2.0-or-later
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sidewinder_core::DeviceDef;
use sidewinder_engine::{Frame, Settings};

use crate::{Backend, BackendError, DeviceInfo};

/// One call made on a [`RecordingBackend`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    /// [`Backend::detect`].
    Detect,
    /// [`Backend::apply_firmware`] with the settings it was given.
    ApplyFirmware(Settings),
    /// [`Backend::send_frame`] with the frame it was given.
    SendFrame(Frame),
}

struct State {
    connected: bool,
    failures: VecDeque<BackendError>,
}

/// A backend that touches nothing and remembers every call, for tests.
///
/// Clones share their state: hand one clone to the code under test (as a
/// `Box<dyn Backend>`) and keep another to inspect calls and to simulate a
/// failing or absent keyboard while it runs.
///
/// Every call is recorded first. A call then fails with the oldest queued
/// [`fail_next`](Self::fail_next) error, or with [`BackendError::NotFound`]
/// while the keyboard is [disconnected](Self::set_connected); otherwise it
/// succeeds and [`detect`](Backend::detect) reports the device's display name.
#[derive(Clone)]
pub struct RecordingBackend {
    calls: Arc<Mutex<Vec<Call>>>,
    state: Arc<Mutex<State>>,
}

impl Default for RecordingBackend {
    fn default() -> Self {
        Self::new()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl RecordingBackend {
    /// A connected keyboard and an empty call log.
    #[must_use]
    pub fn new() -> Self {
        Self {
            calls: Arc::default(),
            state: Arc::new(Mutex::new(State {
                connected: true,
                failures: VecDeque::new(),
            })),
        }
    }

    /// The call log. Every clone of this backend appends to the same one.
    #[must_use]
    pub fn calls(&self) -> Arc<Mutex<Vec<Call>>> {
        Arc::clone(&self.calls)
    }

    /// A copy of the calls recorded so far, oldest first.
    #[must_use]
    pub fn recorded(&self) -> Vec<Call> {
        lock(&self.calls).clone()
    }

    /// Make the keyboard visible or absent. While absent every call fails with
    /// [`BackendError::NotFound`].
    pub fn set_connected(&self, connected: bool) {
        lock(&self.state).connected = connected;
    }

    /// Make the next call fail with `error`. Several queued errors fail that
    /// many calls in turn.
    pub fn fail_next(&self, error: BackendError) {
        lock(&self.state).failures.push_back(error);
    }

    fn record(&self, call: Call) -> Result<(), BackendError> {
        lock(&self.calls).push(call);
        let mut state = lock(&self.state);
        if let Some(error) = state.failures.pop_front() {
            return Err(error);
        }
        if state.connected {
            Ok(())
        } else {
            Err(BackendError::NotFound(
                "recording keyboard is disconnected".into(),
            ))
        }
    }
}

impl Backend for RecordingBackend {
    fn detect(&mut self, device: &DeviceDef) -> Result<DeviceInfo, BackendError> {
        self.record(Call::Detect)?;
        Ok(DeviceInfo {
            name: device.name.clone(),
        })
    }

    fn apply_firmware(
        &mut self,
        _device: &DeviceDef,
        settings: &Settings,
    ) -> Result<(), BackendError> {
        self.record(Call::ApplyFirmware(settings.clone()))
    }

    fn send_frame(&mut self, _device: &DeviceDef, frame: &Frame) -> Result<(), BackendError> {
        self.record(Call::SendFrame(frame.clone()))
    }
}

#[cfg(test)]
mod tests {
    use sidewinder_core::Rgb;
    use sidewinder_engine::{EffectId, Layout};

    use super::*;

    fn device() -> DeviceDef {
        sidewinder_devices::builtin()[0].clone()
    }

    #[test]
    fn calls_are_recorded_in_order_through_a_shared_handle() {
        let device = device();
        let probe = RecordingBackend::new();
        let mut backend: Box<dyn Backend> = Box::new(probe.clone());
        let settings = Settings {
            effect: EffectId::WAVE,
            ..Settings::default()
        };
        let mut frame = Frame::new(&Layout::from_device(&device));
        frame.set(0, Rgb::new(1, 2, 3));

        assert_eq!(backend.detect(&device).unwrap().name, device.name);
        backend.apply_firmware(&device, &settings).unwrap();
        backend.send_frame(&device, &frame).unwrap();

        assert_eq!(
            *probe.calls().lock().unwrap(),
            [
                Call::Detect,
                Call::ApplyFirmware(settings),
                Call::SendFrame(frame)
            ]
        );
    }

    #[test]
    fn a_disconnected_keyboard_is_not_found_but_calls_are_still_recorded() {
        let device = device();
        let mut backend = RecordingBackend::new();
        backend.set_connected(false);
        assert!(matches!(
            backend.detect(&device),
            Err(BackendError::NotFound(_))
        ));
        assert!(matches!(
            backend.apply_firmware(&device, &Settings::default()),
            Err(BackendError::NotFound(_))
        ));
        backend.set_connected(true);
        assert!(backend.detect(&device).is_ok());
        assert_eq!(
            backend.recorded(),
            [
                Call::Detect,
                Call::ApplyFirmware(Settings::default()),
                Call::Detect
            ]
        );
    }

    #[test]
    fn injected_failures_apply_to_one_call_each_in_queue_order() {
        let device = device();
        let mut backend = RecordingBackend::new();
        backend.fail_next(BackendError::Timeout("first".into()));
        backend.fail_next(BackendError::Io("second".into()));
        assert_eq!(
            backend.apply_firmware(&device, &Settings::default()),
            Err(BackendError::Timeout("first".into()))
        );
        assert_eq!(
            backend.detect(&device),
            Err(BackendError::Io("second".into()))
        );
        assert!(backend.detect(&device).is_ok());
    }
}
