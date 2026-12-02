// SPDX-License-Identifier: GPL-2.0-or-later
//! The `openrgb --server` supervisor against a fake `openrgb` shell script and
//! fake SDK servers on ephemeral loopback ports. The real binary, the real
//! server port and the hardware are never touched.
#![allow(missing_docs)]

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use sidewinder_backend::{OpenRgbConfig, OpenRgbServer, ServerTimings};

/// Writing an executable and running it while another thread forks can fail
/// with "text file busy", so tests that do both take turns.
static SERIAL: Mutex<()> = Mutex::new(());

const WAIT: Duration = Duration::from_secs(5);

struct Fake {
    _turn: MutexGuard<'static, ()>,
    dir: tempfile::TempDir,
    binary: PathBuf,
}

impl Fake {
    /// A fake `openrgb` that appends one argument per line to `args`, then
    /// runs `tail`, in which `@DIR@` stands for the script's directory.
    fn new(tail: &str) -> Self {
        let turn = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("openrgb");
        let dir_text = dir.path().display().to_string();
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" >> '{dir_text}/args'\n{}\n",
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

    /// Runs until killed: records its pid, then becomes a long `sleep`.
    fn long_running() -> Self {
        Self::new("echo $$ > '@DIR@/pid'\nexec sleep 30")
    }

    fn config(&self, port: u16) -> OpenRgbConfig {
        OpenRgbConfig {
            binary: self.binary.clone(),
            sdk_port: port,
            io_timeout: Duration::from_millis(200),
            ..OpenRgbConfig::default()
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn args(&self) -> Vec<String> {
        fs::read_to_string(self.path("args"))
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// The pid the script recorded, once it has.
    fn pid(&self) -> Option<u32> {
        fs::read_to_string(self.path("pid"))
            .ok()
            .and_then(|text| text.trim().parse().ok())
    }

    fn wait_for_pid(&self) -> u32 {
        wait_until("the fake server to record its pid", || self.pid())
    }

    /// Spawn timestamps in nanoseconds, from scripts that log them.
    fn stamps(&self) -> Vec<u64> {
        fs::read_to_string(self.path("stamps"))
            .map(|text| text.lines().filter_map(|l| l.trim().parse().ok()).collect())
            .unwrap_or_default()
    }
}

fn timings(restart_ms: u64, backoff_ms: u64, fast_exit_ms: u64) -> ServerTimings {
    ServerTimings {
        restart_delay: Duration::from_millis(restart_ms),
        backoff_delay: Duration::from_millis(backoff_ms),
        fast_exit: Duration::from_millis(fast_exit_ms),
        poll: Duration::from_millis(5),
        terminate_grace: Duration::from_millis(200),
    }
}

fn wait_until<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(2));
    }
}

fn wait_for_spawns(server: &OpenRgbServer, n: u64) {
    wait_until(&format!("{n} spawns"), || {
        (server.spawn_count() >= n).then_some(())
    });
}

/// A pid is gone only when it is not even a zombie.
fn process_exists(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// A port with nothing listening on it.
fn closed_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// A fake SDK server: answers the controller-count request with `count`, or
/// (`None`) accepts connections and never replies.
struct FakeSdk {
    port: u16,
    connections: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FakeSdk {
    fn start(count: Option<u32>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let connections = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, halt) = (Arc::clone(&connections), Arc::clone(&stop));
        let thread = thread::spawn(move || {
            let mut serving = Vec::new();
            while !halt.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        seen.fetch_add(1, Ordering::SeqCst);
                        let halt = Arc::clone(&halt);
                        serving.push(thread::spawn(move || serve(stream, count, &halt)));
                    }
                    Err(_) => thread::sleep(Duration::from_millis(2)),
                }
            }
            for handle in serving {
                let _ = handle.join();
            }
        });
        Self {
            port,
            connections,
            stop,
            thread: Some(thread),
        }
    }

    fn connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }
}

impl Drop for FakeSdk {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(mut stream: TcpStream, count: Option<u32>, halt: &AtomicBool) {
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(20)))
        .unwrap();
    while !halt.load(Ordering::SeqCst) {
        let mut header = [0u8; 16];
        match stream.read_exact(&mut header) {
            Ok(()) => {}
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => return,
        }
        let word = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
        let mut payload = vec![0u8; word(12) as usize];
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        if stream.read_exact(&mut payload).is_err() {
            return;
        }
        stream
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        // Only the controller-count request (opcode 0) gets a reply.
        if let (0, Some(count)) = (word(8), count) {
            let mut bytes = b"ORGB".to_vec();
            bytes.extend_from_slice(&0u32.to_le_bytes());
            bytes.extend_from_slice(&0u32.to_le_bytes());
            bytes.extend_from_slice(&4u32.to_le_bytes());
            bytes.extend_from_slice(&count.to_le_bytes());
            let _ = stream.write_all(&bytes);
        }
    }
}

#[test]
fn a_new_supervisor_runs_nothing_and_connects_to_nothing() {
    let fake = Fake::long_running();
    let sdk = FakeSdk::start(Some(1));
    let server = OpenRgbServer::new(&fake.config(sdk.port), timings(20, 400, 5000));
    thread::sleep(Duration::from_millis(100));
    assert!(!server.is_up());
    assert_eq!(server.spawn_count(), 0);
    assert_eq!(sdk.connections(), 0);
    assert!(fake.args().is_empty());
    // Restart and stop while idle do nothing either.
    server.restart("idle");
    server.stop();
    thread::sleep(Duration::from_millis(50));
    assert_eq!(server.spawn_count(), 0);
    assert!(fake.args().is_empty());
    assert_eq!(sdk.connections(), 0);
}

#[test]
fn it_spawns_the_server_with_exactly_the_documented_arguments_and_drop_kills_it() {
    let fake = Fake::long_running();
    let port = closed_port();
    let server = OpenRgbServer::new(&fake.config(port), timings(20, 400, 5000));
    server.ensure_running();
    assert!(server.is_up());
    assert_eq!(server.spawn_count(), 1);
    let pid = fake.wait_for_pid();
    assert_eq!(
        fake.args(),
        ["--server", "--server-host", "127.0.0.1", "--server-port"]
            .map(str::to_owned)
            .into_iter()
            .chain([port.to_string()])
            .collect::<Vec<_>>()
    );
    // Idempotent: asking again neither spawns nor restarts.
    server.ensure_running();
    thread::sleep(Duration::from_millis(50));
    assert_eq!(server.spawn_count(), 1);
    assert!(process_exists(pid));

    drop(server);
    assert!(!process_exists(pid), "child outlived the supervisor");
}

#[test]
fn it_adopts_an_external_server_with_controllers_and_does_not_spawn() {
    let fake = Fake::long_running();
    let sdk = FakeSdk::start(Some(2));
    let server = OpenRgbServer::new(&fake.config(sdk.port), timings(20, 100, 5000));
    server.ensure_running();
    assert!(server.is_up());
    thread::sleep(Duration::from_millis(250)); // across a re-probe
    assert!(server.is_up());
    assert_eq!(server.spawn_count(), 0);
    assert!(fake.args().is_empty());
    assert!(sdk.connections() >= 1);

    // Not ours to kill: stop leaves it running but ends the watch, and a
    // restart request while idle does nothing.
    server.stop();
    server.restart("test");
    thread::sleep(Duration::from_millis(100));
    assert!(!server.is_up(), "stopped means idle, even when adopted");
    assert_eq!(server.spawn_count(), 0);
    assert!(sdk.connections() >= 1, "the external server was left alone");
    server.ensure_running();
    assert!(server.is_up(), "asking again adopts it again");
    assert_eq!(server.spawn_count(), 0);
}

#[test]
fn an_adopted_server_that_goes_away_is_replaced_by_our_own() {
    let fake = Fake::long_running();
    let sdk = FakeSdk::start(Some(1));
    let port = sdk.port;
    let server = OpenRgbServer::new(&fake.config(port), timings(20, 5000, 5000));
    server.ensure_running();
    assert_eq!(server.spawn_count(), 0);
    drop(sdk);
    server.restart("the external server died");
    wait_for_spawns(&server, 1);
    fake.wait_for_pid();
    assert!(fake.args().contains(&port.to_string()));
}

#[test]
fn stopping_while_an_external_server_is_adopted_ends_the_watch_for_good() {
    let fake = Fake::long_running();
    let sdk = FakeSdk::start(Some(1));
    let port = sdk.port;
    // A short re-check interval: a monitor that was left running would spawn
    // our own server soon after the external one disappears.
    let server = OpenRgbServer::new(&fake.config(port), timings(20, 100, 5000));
    server.ensure_running();
    assert!(server.is_up());
    server.stop();
    assert!(!server.is_up(), "stopped means idle");
    drop(sdk);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(
        server.spawn_count(),
        0,
        "a stopped supervisor starts nothing"
    );
}

#[test]
fn a_server_listing_no_controllers_is_not_adopted() {
    let fake = Fake::long_running();
    let sdk = FakeSdk::start(Some(0));
    let server = OpenRgbServer::new(&fake.config(sdk.port), timings(20, 400, 5000));
    server.ensure_running();
    assert_eq!(server.spawn_count(), 1);
    fake.wait_for_pid();
}

#[test]
fn a_listener_that_never_replies_is_not_adopted() {
    let fake = Fake::long_running();
    let sdk = FakeSdk::start(None);
    let server = OpenRgbServer::new(&fake.config(sdk.port), timings(20, 400, 5000));
    let started = Instant::now();
    server.ensure_running();
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(server.spawn_count(), 1);
    fake.wait_for_pid();
}

#[test]
fn restart_kills_the_child_and_a_new_one_appears_without_counting_as_a_failure() {
    let fake = Fake::long_running();
    // A large fast-exit window and a long backoff: if a restart counted as a
    // fast failure, the third would push the next spawn out past the wait.
    let server = OpenRgbServer::new(&fake.config(closed_port()), timings(20, 3000, 60_000));
    server.ensure_running();
    let mut previous = fake.wait_for_pid();
    for n in 2..=5 {
        let _ = fs::remove_file(fake.path("pid"));
        server.restart("test");
        wait_for_spawns(&server, n);
        let pid = fake.wait_for_pid();
        assert_ne!(pid, previous);
        assert!(!process_exists(previous), "old child still around");
        assert!(server.is_up());
        previous = pid;
    }
    assert_eq!(server.spawn_count(), 5);
}

#[test]
fn stop_ends_the_child_and_ensure_running_starts_a_fresh_one() {
    let fake = Fake::long_running();
    let server = OpenRgbServer::new(&fake.config(closed_port()), timings(20, 400, 5000));
    server.ensure_running();
    let first = fake.wait_for_pid();
    server.stop();
    assert!(!server.is_up());
    assert!(!process_exists(first));
    thread::sleep(Duration::from_millis(100));
    assert_eq!(
        server.spawn_count(),
        1,
        "stopped supervisors do not respawn"
    );

    let _ = fs::remove_file(fake.path("pid"));
    server.ensure_running();
    assert_eq!(server.spawn_count(), 2);
    assert!(server.is_up());
    assert_ne!(fake.wait_for_pid(), first);
}

#[test]
fn an_immediate_failure_respawns_after_restart_delay_then_backs_off_after_three() {
    let fake = Fake::new("date +%s%N >> '@DIR@/stamps'\nexit 1");
    let server = OpenRgbServer::new(&fake.config(closed_port()), timings(20, 600, 5000));
    server.ensure_running();
    let stamps = wait_until("four spawns", || {
        let stamps = fake.stamps();
        (stamps.len() >= 4).then_some(stamps)
    });
    let gap = |n: usize| Duration::from_nanos(stamps[n + 1] - stamps[n]);
    assert!(gap(0) < Duration::from_millis(300), "{:?}", gap(0));
    assert!(gap(1) < Duration::from_millis(300), "{:?}", gap(1));
    assert!(gap(2) >= Duration::from_millis(600), "{:?}", gap(2));
}

#[test]
fn a_clean_exit_after_a_long_run_resets_the_fast_failure_count() {
    // Spawns 1 and 2 fail at once (count 2), spawn 3 runs past fast_exit and
    // exits 0 (count reset), spawns 4.. fail at once. Without the reset the
    // very first of those would hit the backoff; with it the third does.
    let fake = Fake::new(
        "date +%s%N >> '@DIR@/stamps'\n\
         n=$(wc -l < '@DIR@/stamps')\n\
         if [ \"$n\" -eq 3 ]; then sleep 0.3; exit 0; fi\n\
         exit 1",
    );
    let server = OpenRgbServer::new(&fake.config(closed_port()), timings(20, 800, 150));
    server.ensure_running();
    let stamps = wait_until("seven spawns", || {
        let stamps = fake.stamps();
        (stamps.len() >= 7).then_some(stamps)
    });
    let gap = |n: usize| Duration::from_nanos(stamps[n + 1] - stamps[n]);
    assert!(gap(3) < Duration::from_millis(400), "{:?}", gap(3));
    assert!(gap(4) < Duration::from_millis(400), "{:?}", gap(4));
    assert!(gap(5) >= Duration::from_millis(800), "{:?}", gap(5));
}

#[test]
fn drop_kills_a_child_that_ignores_sigterm_after_the_grace_and_does_not_hang() {
    let fake = Fake::new("trap '' TERM\necho $$ > '@DIR@/pid'\nexec sleep 30");
    let server = OpenRgbServer::new(&fake.config(closed_port()), timings(20, 400, 5000));
    server.ensure_running();
    let pid = fake.wait_for_pid();
    let started = Instant::now();
    drop(server);
    let took = started.elapsed();
    assert!(!process_exists(pid), "child survived the drop");
    assert!(
        took >= Duration::from_millis(150),
        "killed before the grace: {took:?}"
    );
    assert!(took < Duration::from_secs(3), "drop hung: {took:?}");
}

#[test]
fn drop_interrupts_a_long_respawn_wait() {
    let fake = Fake::new("exit 1");
    let server = OpenRgbServer::new(&fake.config(closed_port()), timings(60_000, 60_000, 5000));
    server.ensure_running();
    wait_until("the child to exit", || {
        (!fake.args().is_empty() && !server.is_up()).then_some(())
    });
    let started = Instant::now();
    drop(server);
    assert!(started.elapsed() < Duration::from_secs(2));
}
