// SPDX-License-Identifier: GPL-2.0-or-later
//! `apply_firmware` against a fake `openrgb` shell script that records its
//! arguments. The real binary is never run.
#![allow(missing_docs)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sidewinder_backend::{Backend, BackendError, OpenRgbBackend, OpenRgbConfig};
use sidewinder_core::{DeviceDef, Rgb};
use sidewinder_engine::{EffectId, Settings, Value};

/// Writing an executable and running it while another thread forks can fail
/// with "text file busy", so tests that do both take turns.
static SERIAL: Mutex<()> = Mutex::new(());

struct Fake {
    _turn: MutexGuard<'static, ()>,
    dir: tempfile::TempDir,
    binary: PathBuf,
}

impl Fake {
    /// A fake `openrgb` that records one argument per line in `args`, then runs
    /// `tail`, in which `@DIR@` stands for the script's temporary directory.
    fn new(tail: &str) -> Self {
        let turn = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("openrgb");
        let dir_text = dir.path().display().to_string();
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{dir_text}/args'\n{}\n",
            tail.replace("@DIR@", &dir_text)
        );
        fs::write(&binary, script).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
        Self {
            _turn: turn,
            dir,
            binary,
        }
    }

    fn backend(&self, command_timeout: Duration) -> OpenRgbBackend {
        OpenRgbBackend::new(OpenRgbConfig {
            binary: self.binary.clone(),
            command_timeout,
            // No SDK server is involved; nothing here may connect to one.
            sdk_port: 1,
            ..OpenRgbConfig::default()
        })
    }

    fn argv(&self) -> Vec<String> {
        fs::read_to_string(self.dir.path().join("args"))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
}

fn device() -> DeviceDef {
    sidewinder_devices::builtin()[0].clone()
}

fn static_settings() -> Settings {
    let mut settings = Settings::default();
    settings
        .params
        .set("colour", Value::Colour(Rgb::new(0, 0xaa, 0xff)));
    settings.brightness = 65;
    settings
}

#[test]
fn static_is_run_with_noautoconnect_first_and_the_exact_argv() {
    let fake = Fake::new("exit 0");
    fake.backend(Duration::from_secs(10))
        .apply_firmware(&device(), &static_settings())
        .unwrap();
    assert_eq!(
        fake.argv(),
        [
            "--noautoconnect",
            "--device",
            "Blackwidow V4 Pro 75%",
            "--mode",
            "static",
            "--color",
            "00AAFF",
            "--brightness",
            "65",
        ]
    );
}

#[test]
fn wave_keeps_its_two_word_values_as_single_arguments_and_omits_direction() {
    let fake = Fake::new("exit 0");
    let mut wave = Settings {
        effect: EffectId::WAVE,
        brightness: 90,
        ..Settings::default()
    };
    wave.params.set("speed", Value::Int(30));
    wave.params.set("direction", Value::Choice("left"));
    fake.backend(Duration::from_secs(10))
        .apply_firmware(&device(), &wave)
        .unwrap();
    assert_eq!(
        fake.argv(),
        [
            "--noautoconnect",
            "--device",
            "Blackwidow V4 Pro 75%",
            "--mode",
            "wave",
            "--brightness",
            "90",
            "--speed",
            "30",
        ]
    );

    let spectrum = Settings {
        effect: EffectId::SPECTRUM,
        ..Settings::default()
    };
    fake.backend(Duration::from_secs(10))
        .apply_firmware(&device(), &spectrum)
        .unwrap();
    assert_eq!(fake.argv()[4], "spectrum cycle");
}

#[test]
fn a_failing_command_reports_its_exit_code_and_trimmed_stderr() {
    let fake = Fake::new("echo '  no device found  ' >&2\nexit 3");
    let error = fake
        .backend(Duration::from_secs(10))
        .apply_firmware(&device(), &static_settings())
        .unwrap_err();
    match error {
        BackendError::CommandFailed {
            what,
            exit_code,
            stderr,
        } => {
            assert_eq!(exit_code, Some(3));
            assert_eq!(stderr, "no device found");
            assert!(what.contains("--noautoconnect"), "{what}");
        }
        other => panic!("expected CommandFailed, got {other:?}"),
    }
}

#[test]
fn a_command_that_overruns_is_killed_and_reported_as_a_timeout() {
    let fake = Fake::new("echo $$ > '@DIR@/pid'\nexec sleep 30");
    // The script's pid is also the pid of the `sleep` it becomes.
    let fake_pid = fake.path("pid");

    let started = Instant::now();
    let error = fake
        .backend(Duration::from_millis(800))
        .apply_firmware(&device(), &static_settings())
        .unwrap_err();
    assert!(matches!(error, BackendError::Timeout(_)), "{error:?}");
    assert!(started.elapsed() < Duration::from_secs(10));

    let pid = fs::read_to_string(&fake_pid).unwrap().trim().to_owned();
    assert!(
        !Path::new("/proc").join(&pid).exists(),
        "process {pid} is still alive"
    );
}

#[test]
fn a_missing_binary_is_an_io_error_not_a_panic() {
    let mut backend = OpenRgbBackend::new(OpenRgbConfig {
        binary: PathBuf::from("/nonexistent/openrgb"),
        sdk_port: 1,
        ..OpenRgbConfig::default()
    });
    assert!(matches!(
        backend.apply_firmware(&device(), &static_settings()),
        Err(BackendError::Io(_))
    ));
}

#[test]
fn a_software_effect_never_starts_a_process() {
    let fake = Fake::new("exit 0");
    let rainbow = Settings {
        effect: EffectId::VERTICAL_RAINBOW,
        ..Settings::default()
    };
    assert!(matches!(
        fake.backend(Duration::from_secs(10))
            .apply_firmware(&device(), &rainbow),
        Err(BackendError::Unsupported(_))
    ));
    assert!(!fake.path("args").exists());
}
