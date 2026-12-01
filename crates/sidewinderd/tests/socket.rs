// SPDX-License-Identifier: GPL-2.0-or-later
//! The daemon over a real unix socket.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use sidewinder_backend::{Call, RecordingBackend};
use sidewinder_ipc::{ErrorCode, MAX_LINE, Request, Response};
use sidewinder_profiles::Collection;
use sidewinderd::{Daemon, Options, Persistence, bind, serve};

struct Running {
    shutdown: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    rec: RecordingBackend,
}

impl Running {
    fn start(path: &Path) -> Self {
        let rec = RecordingBackend::new();
        let daemon = Arc::new(Daemon::new(
            &sidewinder_devices::builtin()[0],
            Box::new(rec.clone()),
            Collection::seeded(),
            Persistence::Memory,
            Options::default(),
        ));
        let listener = bind(path).expect("bind");
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&shutdown);
        let thread = std::thread::spawn(move || serve(&daemon, &listener, &flag).expect("serve"));
        Self {
            shutdown,
            thread: Some(thread),
            rec,
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.join().expect("the server thread ends");
        }
    }
}

const WAIT: Duration = Duration::from_secs(5);

fn read_response(reader: &mut BufReader<UnixStream>) -> Response {
    let mut line = String::new();
    reader.read_line(&mut line).expect("a response line");
    serde_json::from_str(&line).unwrap_or_else(|e| panic!("bad response {line:?}: {e}"))
}

#[test]
fn a_client_gets_answers_and_the_status_request_only_looks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.sock");
    let server = Running::start(&path);

    let response = sidewinder_ipc::request(&path, &Request::Status, WAIT).unwrap();
    assert!(matches!(response, Response::Status(_)));
    let response = sidewinder_ipc::request(&path, &Request::Profiles, WAIT).unwrap();
    assert!(matches!(response, Response::Profiles { .. }));
    assert!(
        server
            .rec
            .recorded()
            .iter()
            .all(|c| matches!(c, Call::Detect))
    );
}

#[test]
fn the_socket_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.sock");
    let _server = Running::start(&path);
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn a_bad_line_gets_an_error_and_the_connection_stays_usable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.sock");
    let _server = Running::start(&path);

    let stream = UnixStream::connect(&path).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    writer.write_all(b"this is not json\n").unwrap();
    let Response::Error { code, .. } = read_response(&mut reader) else {
        panic!("expected an error")
    };
    assert_eq!(code, ErrorCode::Invalid);
    writer.write_all(b"{\"cmd\":\"off\"}\n").unwrap();
    assert!(matches!(
        read_response(&mut reader),
        Response::Error {
            code: ErrorCode::Invalid,
            ..
        }
    ));
    writer.write_all(b"{\"cmd\":\"status\"}\n").unwrap();
    assert!(matches!(read_response(&mut reader), Response::Status(_)));
}

#[test]
fn an_oversized_request_is_refused_and_the_daemon_carries_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.sock");
    let server = Running::start(&path);

    let stream = UnixStream::connect(&path).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    writer.write_all(&vec![b'x'; MAX_LINE + 10]).ok();
    assert!(matches!(
        read_response(&mut reader),
        Response::Error {
            code: ErrorCode::Invalid,
            ..
        }
    ));

    let response = sidewinder_ipc::request(&path, &Request::Status, WAIT).unwrap();
    assert!(matches!(response, Response::Status(_)));
    assert!(
        server
            .rec
            .recorded()
            .iter()
            .all(|c| matches!(c, Call::Detect))
    );
}

#[test]
fn a_second_daemon_is_refused_but_a_stale_socket_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.sock");
    {
        let _server = Running::start(&path);
        let error = bind(&path).expect_err("the first daemon still answers");
        assert_eq!(error.kind(), std::io::ErrorKind::AddrInUse);
    }
    // A crashed daemon leaves its socket file behind.
    drop(UnixListener::bind(dir.path().join("stale.sock")).unwrap());
    assert!(dir.path().join("stale.sock").exists());
    assert!(bind(&dir.path().join("stale.sock")).is_ok());
}
