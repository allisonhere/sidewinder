// SPDX-License-Identifier: GPL-2.0-or-later
//! The daemon against a recording backend: no hardware, no OpenRGB.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sidewinder_backend::{BackendError, Call, RecordingBackend};
use sidewinder_engine::{Layout, compose};
use sidewinder_ipc::{
    ErrorCode, OverridesWire, ProfileWire, Request, Response, SettingsWire, StatusWire,
};
use sidewinder_profiles::{Collection, Store};
use sidewinderd::{Daemon, Options, Persistence};

const FAST: Duration = Duration::from_millis(5);

fn device() -> &'static sidewinder_core::DeviceDef {
    &sidewinder_devices::builtin()[0]
}

fn daemon_with(rec: &RecordingBackend, persistence: Persistence, profiles: Collection) -> Daemon {
    Daemon::new(
        device(),
        Box::new(rec.clone()),
        profiles,
        persistence,
        Options {
            frame_interval: FAST,
            ..Options::default()
        },
    )
}

fn daemon(rec: &RecordingBackend) -> Daemon {
    daemon_with(rec, Persistence::Memory, Collection::seeded())
}

fn wire(effect: &str, brightness: u8, params: &[(&str, Value)]) -> SettingsWire {
    SettingsWire {
        effect: effect.to_owned(),
        brightness,
        params: params
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn apply(daemon: &Daemon, settings: SettingsWire, overrides: OverridesWire) -> Response {
    daemon.handle(Request::Apply {
        settings,
        overrides,
    })
}

fn status(daemon: &Daemon) -> StatusWire {
    match daemon.handle(Request::Status) {
        Response::Status(status) => status,
        other => panic!("expected a status, got {other:?}"),
    }
}

fn error_code(response: &Response) -> ErrorCode {
    match response {
        Response::Error { code, .. } => *code,
        other => panic!("expected an error, got {other:?}"),
    }
}

fn lighting_calls(rec: &RecordingBackend) -> Vec<Call> {
    rec.recorded()
        .into_iter()
        .filter(|c| !matches!(c, Call::Detect))
        .collect()
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_new_daemon_and_a_status_request_send_no_lighting() {
    let rec = RecordingBackend::new();
    let daemon = daemon(&rec);
    assert!(
        rec.recorded().is_empty(),
        "construction must not touch the backend"
    );

    let s = status(&daemon);
    assert!(s.device.expect("a device").connected);
    assert!(s.last_applied.is_none());
    assert_eq!(rec.recorded(), vec![Call::Detect], "status may only look");
    assert!(matches!(
        daemon.handle(Request::Profiles),
        Response::Profiles { .. }
    ));
    assert!(lighting_calls(&rec).is_empty());
}

#[test]
fn a_firmware_effect_is_sent_once_and_remembered() {
    let rec = RecordingBackend::new();
    let daemon = daemon(&rec);
    let settings = wire("static", 72, &[("colour", json!("#00aaff"))]);
    assert_eq!(
        apply(&daemon, settings.clone(), OverridesWire::default()),
        Response::Applied {
            effect: "static".to_owned()
        }
    );

    let calls = lighting_calls(&rec);
    assert_eq!(calls.len(), 1);
    let Call::ApplyFirmware(sent) = &calls[0] else {
        panic!("expected a firmware command, got {calls:?}")
    };
    assert_eq!(
        SettingsWire::from_settings(sent),
        SettingsWire::from_settings(&settings.into_settings().unwrap())
    );

    let s = status(&daemon);
    assert_eq!(s.last_applied.expect("remembered").brightness, 72);
    assert!(s.streaming.is_none() && s.active_profile.is_none());
}

#[test]
fn unsafe_requests_are_refused_before_anything_is_sent() {
    let rec = RecordingBackend::new();
    let daemon = daemon(&rec);
    let dim = apply(&daemon, wire("static", 34, &[]), OverridesWire::default());
    assert_eq!(error_code(&dim), ErrorCode::Safety);
    let black = apply(
        &daemon,
        wire("static", 80, &[("colour", json!("#000000"))]),
        OverridesWire::default(),
    );
    assert_eq!(error_code(&black), ErrorCode::Safety);
    let mut painted = OverridesWire::default();
    painted
        .keys
        .insert("2,5".to_owned(), sidewinder_core::Rgb::BLACK);
    let black_key = apply(&daemon, wire("direct", 80, &[]), painted);
    assert_eq!(error_code(&black_key), ErrorCode::Safety);
    // Dim but not black: the frame would be visibly dark at the floor.
    let murky = apply(
        &daemon,
        wire("direct", 35, &[("colour", json!("#010101"))]),
        OverridesWire::default(),
    );
    assert_eq!(error_code(&murky), ErrorCode::Safety);

    assert!(lighting_calls(&rec).is_empty(), "{:?}", rec.recorded());
    assert!(status(&daemon).last_applied.is_none());
}

#[test]
fn unknown_effects_and_malformed_data_are_invalid_not_defaults() {
    let rec = RecordingBackend::new();
    let daemon = daemon(&rec);
    for settings in [
        wire("off", 80, &[]),
        wire("static", 80, &[("colour", json!("blue"))]),
    ] {
        assert_eq!(
            error_code(&apply(&daemon, settings, OverridesWire::default())),
            ErrorCode::Invalid
        );
    }
    let mut bad = OverridesWire::default();
    bad.keys
        .insert("nonsense".to_owned(), sidewinder_core::Rgb::WHITE);
    assert_eq!(
        error_code(&apply(&daemon, wire("direct", 80, &[]), bad)),
        ErrorCode::Invalid
    );
    assert!(rec.recorded().is_empty());
}

#[test]
fn painted_keys_go_out_as_one_frame_scaled_by_brightness() {
    let rec = RecordingBackend::new();
    let daemon = daemon(&rec);
    let mut painted = OverridesWire::default();
    painted
        .keys
        .insert("2,5".to_owned(), sidewinder_core::Rgb::new(255, 0, 0));
    let settings = wire("direct", 50, &[("colour", json!("#0000ff"))]);
    let expected = {
        let s = settings.into_settings().unwrap();
        let o = painted.into_overrides().unwrap();
        compose(&s, &o, &Layout::from_device(device()), 0.0).scaled(0.5)
    };
    assert!(matches!(
        apply(&daemon, settings, painted),
        Response::Applied { .. }
    ));

    let calls = lighting_calls(&rec);
    assert_eq!(calls, vec![Call::SendFrame(expected.clone())]);
    let layout = Layout::from_device(device());
    assert_eq!(expected.cells().len(), layout.cell_count());
    assert_ne!(
        expected.get(layout.index(2, 5)),
        expected.get(layout.index(2, 6)),
        "the painted key stands out"
    );
    assert!(
        status(&daemon).streaming.is_none(),
        "a still frame is sent once"
    );
}

#[test]
fn a_software_effect_streams_until_the_next_apply_stops_it() {
    let rec = RecordingBackend::new();
    let daemon = daemon(&rec);
    assert!(matches!(
        apply(
            &daemon,
            wire("rainbow-vertical", 80, &[]),
            OverridesWire::default()
        ),
        Response::Applied { .. }
    ));
    wait_for("three frames", || lighting_calls(&rec).len() >= 3);
    assert_eq!(
        status(&daemon).streaming.as_deref(),
        Some("rainbow-vertical")
    );
    let frames = lighting_calls(&rec);
    assert!(frames.iter().all(|c| matches!(c, Call::SendFrame(_))));
    assert_ne!(frames[0], frames[frames.len() - 1], "the picture moves");

    let settings = wire("static", 80, &[]);
    assert!(matches!(
        apply(&daemon, settings, OverridesWire::default()),
        Response::Applied { .. }
    ));
    let after = rec.recorded().len();
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(
        rec.recorded().len(),
        after,
        "no frame may follow the new command"
    );
    assert!(matches!(
        rec.recorded().last(),
        Some(Call::ApplyFirmware(_))
    ));
    assert!(status(&daemon).streaming.is_none());
}

#[test]
fn a_failed_stream_stops_and_is_reported() {
    let rec = RecordingBackend::new();
    let daemon = daemon(&rec);
    apply(
        &daemon,
        wire("rainbow-vertical", 80, &[]),
        OverridesWire::default(),
    );
    rec.fail_next(BackendError::Io("usb went away".to_owned()));
    // The runner makes the failing call, then must stop calling.
    let mut last = 0;
    wait_for("the stream to stop", || {
        let now = rec.recorded().len();
        let stable = now == last;
        last = now;
        std::thread::sleep(Duration::from_millis(40));
        stable
    });
    let s = status(&daemon);
    assert!(s.streaming.is_none(), "{s:?}");
    assert!(s.device.expect("device").connected);
}

#[test]
fn a_backend_failure_is_reported_and_does_not_claim_success() {
    let rec = RecordingBackend::new();
    let daemon = daemon(&rec);
    rec.fail_next(BackendError::CommandFailed {
        what: "openrgb".to_owned(),
        exit_code: Some(1),
        stderr: "boom".to_owned(),
    });
    let response = apply(&daemon, wire("static", 80, &[]), OverridesWire::default());
    assert_eq!(error_code(&response), ErrorCode::Backend);
    assert!(status(&daemon).last_applied.is_none());

    rec.set_connected(false);
    assert_eq!(
        error_code(&apply(
            &daemon,
            wire("static", 80, &[]),
            OverridesWire::default()
        )),
        ErrorCode::Backend
    );
    assert!(!status(&daemon).device.expect("device").connected);
}

#[test]
fn applying_a_profile_by_name_or_id_applies_and_marks_it_active() {
    let rec = RecordingBackend::new();
    let daemon = daemon(&rec);
    assert!(matches!(
        daemon.handle(Request::ApplyProfile {
            profile: "night desk".to_owned()
        }),
        Response::Applied { .. }
    ));
    let calls = lighting_calls(&rec);
    let Call::ApplyFirmware(sent) = &calls[0] else {
        panic!("{calls:?}")
    };
    assert_eq!((sent.effect.as_str(), sent.brightness), ("breathing", 35));
    assert_eq!(status(&daemon).active_profile.as_deref(), Some("night"));
    let Response::Profiles { active, .. } = daemon.handle(Request::Profiles) else {
        panic!()
    };
    assert_eq!(active.as_deref(), Some("night"));

    daemon.handle(Request::ApplyProfile {
        profile: "daily".to_owned(),
    });
    assert_eq!(status(&daemon).active_profile.as_deref(), Some("daily"));
    // A hand-made apply is no longer "the profile".
    apply(&daemon, wire("static", 80, &[]), OverridesWire::default());
    assert_eq!(status(&daemon).active_profile, None);

    let before = rec.recorded().len();
    let missing = daemon.handle(Request::ApplyProfile {
        profile: "nope".to_owned(),
    });
    assert_eq!(error_code(&missing), ErrorCode::NotFound);
    assert_eq!(rec.recorded().len(), before);
}

fn profile(id: &str, name: &str, brightness: u8) -> ProfileWire {
    ProfileWire {
        id: id.to_owned(),
        name: name.to_owned(),
        settings: wire("static", brightness, &[("colour", json!("#ff8800"))]),
        overrides: OverridesWire::default(),
    }
}

#[test]
fn profiles_can_be_saved_and_deleted_but_never_unsafe_or_the_last_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let rec = RecordingBackend::new();
    let daemon = daemon_with(
        &rec,
        Persistence::Disk(Store::new(&path)),
        Collection::seeded(),
    );

    assert_eq!(
        daemon.handle(Request::SaveProfile {
            profile: profile("amber", "Amber", 60)
        }),
        Response::Done
    );
    let on_disk = Store::new(&path).load().unwrap();
    assert!(on_disk.find("amber").is_some(), "saved to disk");

    let unsafe_profile = daemon.handle(Request::SaveProfile {
        profile: profile("dim", "Dim", 20),
    });
    assert_eq!(error_code(&unsafe_profile), ErrorCode::Invalid);
    assert!(Store::new(&path).load().unwrap().find("dim").is_none());

    for id in ["daily", "night", "focus", "rainbow"] {
        assert_eq!(
            daemon.handle(Request::DeleteProfile {
                profile: id.to_owned()
            }),
            Response::Done
        );
    }
    assert_eq!(
        error_code(&daemon.handle(Request::DeleteProfile {
            profile: "amber".to_owned()
        })),
        ErrorCode::Invalid
    );
    let Response::Profiles { profiles, .. } = daemon.handle(Request::Profiles) else {
        panic!()
    };
    assert_eq!(profiles.len(), 1);
    assert!(
        rec.recorded().is_empty(),
        "profile edits never touch the keyboard"
    );
}

#[test]
fn a_damaged_profile_file_is_left_alone_and_profiles_still_apply() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    std::fs::write(&path, "{ not json").unwrap();
    let (persistence, profiles) = Persistence::open(Store::new(&path), None);
    assert!(matches!(persistence, Persistence::Locked(_)));

    let rec = RecordingBackend::new();
    let daemon = daemon_with(&rec, persistence, profiles);
    assert_eq!(
        error_code(&daemon.handle(Request::SaveProfile {
            profile: profile("amber", "Amber", 60)
        })),
        ErrorCode::Storage
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
    assert!(matches!(
        daemon.handle(Request::ApplyProfile {
            profile: "daily".to_owned()
        }),
        Response::Applied { .. }
    ));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{ not json",
        "applying must not rewrite it either"
    );
}

#[test]
fn a_first_start_imports_the_old_apps_profiles_without_writing_anything() {
    let dir = tempfile::tempdir().unwrap();
    let legacy = dir.path().join("old.json");
    std::fs::write(
        &legacy,
        r##"{"profiles":[{"id":"mine","name":"Mine","effectId":"static","brightness":80,"primaryColor":"#112233","secondaryColor":"#445566"}],"activeProfileId":"mine"}"##,
    )
    .unwrap();
    let path = dir.path().join("sidewinder").join("profiles.json");
    let (persistence, profiles) = Persistence::open(Store::new(&path), Some(&legacy));
    assert!(profiles.find("mine").is_some());
    assert!(
        !path.exists(),
        "importing is read-only until something changes"
    );
    assert!(legacy.exists());
    drop(persistence);
}

#[test]
fn shutdown_stops_streaming_and_sends_nothing_more() {
    let rec = RecordingBackend::new();
    let daemon = daemon(&rec);
    apply(&daemon, wire("spectrum", 80, &[]), OverridesWire::default());
    // spectrum is a firmware effect: nothing streams.
    assert!(status(&daemon).streaming.is_none());
    apply(
        &daemon,
        wire("rainbow-vertical", 80, &[]),
        OverridesWire::default(),
    );
    wait_for("a frame", || !lighting_calls(&rec).is_empty());
    daemon.shutdown();
    let after = rec.recorded().len();
    std::thread::sleep(Duration::from_millis(40));
    assert_eq!(rec.recorded().len(), after);
    assert!(status(&daemon).streaming.is_none());
}
