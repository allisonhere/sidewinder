// SPDX-License-Identifier: GPL-2.0-or-later
//! Detection and frame streaming against a fake OpenRGB SDK server on an
//! ephemeral loopback port. The real server and hardware are never touched.
#![allow(missing_docs)]

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use sidewinder_backend::{Backend, BackendError, OpenRgbBackend, OpenRgbConfig};
use sidewinder_core::{DeviceDef, KeyRow, Matrix, Rgb};
use sidewinder_engine::{Frame, Layout};

const UPDATELEDS: u32 = 1050;

/// One request the server received.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Packet {
    connection: usize,
    device_index: u32,
    opcode: u32,
    payload: Vec<u8>,
}

#[derive(Default)]
struct State {
    /// `(name, LED count)` per controller.
    controllers: Vec<(String, u16)>,
    packets: Vec<Packet>,
    connections: Vec<TcpStream>,
}

struct FakeServer {
    port: u16,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn string(out: &mut Vec<u8>, text: &str) {
    out.extend_from_slice(&((text.len() + 1) as u16).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
    out.push(0);
}

/// A protocol-0 controller description with a mode (with colours), a zone (with
/// a matrix map) and `led_count` LEDs of which every fifth is an unnamed gap.
fn controller_data(name: &str, led_count: u16) -> Vec<u8> {
    let u32le = |out: &mut Vec<u8>, n: u32| out.extend_from_slice(&n.to_le_bytes());
    let mut out = vec![0; 4]; // size, patched below
    u32le(&mut out, 5); // device type
    for text in [name, "description", "1.0", "serial", "location"] {
        string(&mut out, text);
    }
    out.extend_from_slice(&1u16.to_le_bytes()); // modes
    u32le(&mut out, 0); // active mode
    string(&mut out, "Static");
    for n in 0..9 {
        u32le(&mut out, n);
    }
    out.extend_from_slice(&2u16.to_le_bytes()); // mode colours
    out.extend_from_slice(&[0xee; 8]);
    out.extend_from_slice(&1u16.to_le_bytes()); // zones
    string(&mut out, "Keyboard");
    for n in 0..4 {
        u32le(&mut out, n);
    }
    out.extend_from_slice(&6u16.to_le_bytes()); // matrix map size
    out.extend_from_slice(&[0xdd; 6]);
    out.extend_from_slice(&led_count.to_le_bytes());
    for i in 0..led_count {
        string(
            &mut out,
            &if i % 5 == 4 {
                String::new()
            } else {
                format!("LED {i}")
            },
        );
        u32le(&mut out, 0);
    }
    let len = out.len() as u32;
    out[..4].copy_from_slice(&len.to_le_bytes());
    out
}

fn reply(stream: &mut TcpStream, device_index: u32, opcode: u32, payload: &[u8]) {
    let mut bytes = b"ORGB".to_vec();
    bytes.extend_from_slice(&device_index.to_le_bytes());
    bytes.extend_from_slice(&opcode.to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(payload);
    let _ = stream.write_all(&bytes);
}

fn serve(mut stream: TcpStream, connection: usize, state: &Mutex<State>) {
    loop {
        let mut header = [0u8; 16];
        if stream.read_exact(&mut header).is_err() {
            return;
        }
        assert_eq!(&header[..4], b"ORGB");
        let word = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
        let mut payload = vec![0u8; word(12) as usize];
        if stream.read_exact(&mut payload).is_err() {
            return;
        }
        let (device_index, opcode) = (word(4), word(8));
        let answer = {
            let mut state = lock(state);
            state.packets.push(Packet {
                connection,
                device_index,
                opcode,
                payload,
            });
            match opcode {
                0 => Some((state.controllers.len() as u32).to_le_bytes().to_vec()),
                1 => state
                    .controllers
                    .get(device_index as usize)
                    .map(|(name, leds)| controller_data(name, *leds)),
                _ => None,
            }
        };
        if let Some(payload) = answer {
            reply(&mut stream, device_index, opcode, &payload);
        }
    }
}

impl FakeServer {
    fn start(controllers: &[(&str, u16)]) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(State {
            controllers: controllers
                .iter()
                .map(|(name, leds)| ((*name).to_owned(), *leds))
                .collect(),
            ..State::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (accept_state, accept_stop) = (Arc::clone(&state), Arc::clone(&stop));
        thread::spawn(move || {
            for (connection, stream) in listener.incoming().enumerate() {
                if accept_stop.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(stream) = stream else { return };
                lock(&accept_state)
                    .connections
                    .push(stream.try_clone().unwrap());
                let state = Arc::clone(&accept_state);
                thread::spawn(move || serve(stream, connection, &state));
            }
        });
        Self { port, state, stop }
    }

    fn backend(&self) -> OpenRgbBackend {
        OpenRgbBackend::new(OpenRgbConfig {
            // Never run: these tests only use SDK calls.
            binary: "/nonexistent/openrgb".into(),
            sdk_port: self.port,
            io_timeout: Duration::from_millis(500),
            ..OpenRgbConfig::default()
        })
    }

    fn packets(&self) -> Vec<Packet> {
        lock(&self.state).packets.clone()
    }

    fn updates(&self) -> Vec<Packet> {
        self.packets()
            .into_iter()
            .filter(|p| p.opcode == UPDATELEDS)
            .collect()
    }

    /// Wait until `n` update packets have arrived.
    fn wait_for_updates(&self, n: usize) -> Vec<Packet> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let updates = self.updates();
            if updates.len() >= n || Instant::now() > deadline {
                return updates;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn connection_count(&self) -> usize {
        lock(&self.state).connections.len()
    }

    fn drop_connections(&self) {
        for stream in lock(&self.state).connections.drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.drop_connections();
        let _ = TcpStream::connect(("127.0.0.1", self.port)); // wake the accept loop
    }
}

fn device() -> DeviceDef {
    sidewinder_devices::builtin()[0].clone()
}

/// A device whose matrix is one row of three cells with a gap in the middle.
fn tiny_device() -> DeviceDef {
    let mut tiny = device();
    let mut keys = tiny.rows[0].keys[..2].to_vec();
    keys[0].col = 0;
    keys[1].col = 2;
    tiny.matrix = Matrix { rows: 1, cols: 3 };
    tiny.underglow.clear();
    tiny.rows = vec![KeyRow { keys }];
    tiny
}

const KEYBOARD: &str = "Razer Blackwidow V4 Pro 75% (Wired)";

#[test]
fn detect_finds_the_device_by_case_insensitive_substring_and_says_hello() {
    let server = FakeServer::start(&[("Some Mouse", 3), (KEYBOARD, 108)]);
    let mut backend = server.backend();
    let info = backend.detect(&device()).unwrap();
    assert_eq!(info.name, KEYBOARD);

    let packets = server.packets();
    // Client name first, with its terminating NUL and no reply expected.
    assert_eq!(
        packets[0],
        Packet {
            connection: 0,
            device_index: 0,
            opcode: 50,
            payload: b"sidewinder\0".to_vec()
        }
    );
    // Then the count and each controller's data up to the match; nothing that
    // changes lighting.
    let requests: Vec<_> = packets[1..]
        .iter()
        .map(|p| (p.opcode, p.device_index))
        .collect();
    assert_eq!(requests, [(0, 0), (1, 0), (1, 1)]);
    assert!(server.updates().is_empty());
}

#[test]
fn detect_matches_a_lower_case_needle_against_a_mixed_case_name() {
    let server = FakeServer::start(&[("RAZER BLACKWIDOW V4 PRO 75%", 108)]);
    assert!(server.backend().detect(&device()).is_ok());
}

#[test]
fn a_server_with_no_controllers_means_not_found() {
    let server = FakeServer::start(&[]);
    assert!(matches!(
        server.backend().detect(&device()),
        Err(BackendError::NotFound(_))
    ));
}

#[test]
fn no_controller_matching_the_name_means_not_found() {
    let server = FakeServer::start(&[("Some Mouse", 3), ("Razer Huntsman", 90)]);
    let mut backend = server.backend();
    assert!(matches!(
        backend.detect(&device()),
        Err(BackendError::NotFound(_))
    ));
    // A server that merely lacks the device is not a broken connection.
    assert!(matches!(
        backend.detect(&device()),
        Err(BackendError::NotFound(_))
    ));
    assert_eq!(server.connection_count(), 1);
}

#[test]
fn a_frame_is_sent_as_one_updateleds_packet_with_the_exact_layout() {
    let server = FakeServer::start(&[("Some Mouse", 3), (KEYBOARD, 3)]);
    let tiny = tiny_device();
    let mut frame = Frame::new(&Layout::from_device(&tiny));
    assert_eq!(frame.cells().len(), 3);
    frame.set(0, Rgb::new(1, 2, 3));
    frame.set(2, Rgb::new(255, 128, 7));

    server.backend().send_frame(&tiny, &frame).unwrap();

    let updates = server.wait_for_updates(1);
    assert_eq!(updates.len(), 1);
    let sent = &updates[0];
    assert_eq!(
        sent.device_index, 1,
        "the keyboard is the second controller"
    );
    assert_eq!(
        sent.payload,
        [
            18, 0, 0, 0, // self-inclusive payload size
            3, 0, // colour count
            1, 2, 3, 0, // cell 0
            0, 0, 0, 0, // the gap
            255, 128, 7, 0, // cell 2
        ]
    );
}

#[test]
fn a_frame_with_the_wrong_number_of_cells_is_refused_and_nothing_is_sent() {
    // The server's array has the gap cells, 108 for the real keyboard; the
    // frame built for a three-cell device must not be accepted for it.
    let server = FakeServer::start(&[(KEYBOARD, 108)]);
    let tiny = tiny_device();
    let frame = Frame::new(&Layout::from_device(&tiny));
    let mut backend = server.backend();

    let error = backend.send_frame(&tiny, &frame).unwrap_err();
    assert!(
        matches!(&error, BackendError::Protocol(m) if m.contains("LED count mismatch")),
        "{error:?}"
    );

    // The backend recovers: a round trip proves earlier packets were handled.
    backend.detect(&device()).unwrap();
    assert!(server.updates().is_empty());

    // And a correctly sized frame still goes out afterwards.
    let device = device();
    let full = Frame::new(&Layout::from_device(&device));
    assert_eq!(full.cells().len(), 108);
    backend.send_frame(&device, &full).unwrap();
    let updates = server.wait_for_updates(1);
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].payload.len(), 4 + 2 + 4 * 108);
}

#[test]
fn after_the_server_drops_the_connection_the_next_call_reconnects() {
    let server = FakeServer::start(&[(KEYBOARD, 3)]);
    let tiny = tiny_device();
    let frame = Frame::new(&Layout::from_device(&tiny));
    let mut backend = server.backend();
    backend.send_frame(&tiny, &frame).unwrap();
    server.wait_for_updates(1);
    assert_eq!(server.connection_count(), 1);

    server.drop_connections();
    thread::sleep(Duration::from_millis(100));

    backend.send_frame(&tiny, &frame).unwrap();
    let updates = server.wait_for_updates(2);
    assert_eq!(updates.len(), 2, "the frame after the drop must arrive");
    assert_eq!(updates[0].connection, 0);
    assert_eq!(updates[1].connection, 1);
    assert_eq!(server.connection_count(), 1, "one fresh connection");
}

#[test]
fn a_silent_server_is_a_timeout_not_a_hang_and_the_next_call_starts_over() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let held = thread::spawn(move || {
        // Accept and say nothing.
        let connections: Vec<_> = listener.incoming().take(2).collect();
        thread::sleep(Duration::from_millis(1500));
        drop(connections);
    });
    let mut backend = OpenRgbBackend::new(OpenRgbConfig {
        sdk_port: port,
        io_timeout: Duration::from_millis(200),
        ..OpenRgbConfig::default()
    });

    let started = Instant::now();
    assert!(matches!(
        backend.detect(&device()),
        Err(BackendError::Timeout(_))
    ));
    assert!(started.elapsed() < Duration::from_secs(2));
    // The second call dials again rather than reusing the dead exchange.
    assert!(matches!(
        backend.detect(&device()),
        Err(BackendError::Timeout(_))
    ));
    held.join().unwrap();
}

#[test]
fn a_refused_connection_is_an_io_error_and_a_later_server_is_picked_up() {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let mut backend = OpenRgbBackend::new(OpenRgbConfig {
        sdk_port: port,
        io_timeout: Duration::from_millis(500),
        ..OpenRgbConfig::default()
    });
    assert!(matches!(
        backend.detect(&device()),
        Err(BackendError::Io(_))
    ));

    // The server comes up on that port afterwards.
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let state = Arc::new(Mutex::new(State {
        controllers: vec![(KEYBOARD.to_owned(), 108)],
        ..State::default()
    }));
    let served = Arc::clone(&state);
    thread::spawn(move || {
        if let Some(Ok(stream)) = listener.incoming().next() {
            serve(stream, 0, &served);
        }
    });
    assert_eq!(backend.detect(&device()).unwrap().name, KEYBOARD);
}

#[test]
fn a_device_without_an_openrgb_name_is_unsupported_and_never_connects() {
    let server = FakeServer::start(&[(KEYBOARD, 108)]);
    let mut nameless = device();
    nameless.openrgb_name = None;
    let mut backend = server.backend();
    assert!(matches!(
        backend.detect(&nameless),
        Err(BackendError::Unsupported(_))
    ));
    assert_eq!(server.connection_count(), 0);
}
