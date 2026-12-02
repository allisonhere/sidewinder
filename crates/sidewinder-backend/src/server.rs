// SPDX-License-Identifier: GPL-2.0-or-later
//! A supervisor for the long-running `openrgb --server` process.
//!
//! Frames go to OpenRGB's SDK server, which has to stay up. Starting it can
//! reset the keyboard's lighting, so an [`OpenRgbServer`] is idle until a
//! caller asks for it ([`OpenRgbServer::ensure_running`]): creating one runs
//! nothing and connects to nothing. Once asked it adopts a working server that
//! is already listening, or spawns its own and keeps it alive with a restart
//! backoff. It only manages a process; it never sends lighting.

use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process};

use crate::OpenRgbConfig;
use crate::sdk::SdkClient;

/// Consecutive fast failures after which restarts back off.
const FAST_FAIL_LIMIT: u32 = 3;
/// Longest sleep while waiting for a child to exit after SIGTERM.
const TERMINATE_POLL: Duration = Duration::from_millis(10);

/// How the supervisor paces itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerTimings {
    /// Wait before respawning an exited or restarted server.
    pub restart_delay: Duration,
    /// Wait before respawning once the server failed fast three times in a
    /// row; also how often an adopted external server is looked at again.
    pub backoff_delay: Duration,
    /// A non-zero exit sooner than this after the spawn is a fast failure.
    pub fast_exit: Duration,
    /// How often the child is checked for having exited.
    pub poll: Duration,
    /// How long a child gets after SIGTERM before it is killed.
    pub terminate_grace: Duration,
}

impl Default for ServerTimings {
    /// 3 s restart delay, 30 s backoff, 5 s fast-exit window, 100 ms poll and
    /// 2 s termination grace.
    fn default() -> Self {
        Self {
            restart_delay: Duration::from_secs(3),
            backoff_delay: Duration::from_secs(30),
            fast_exit: Duration::from_secs(5),
            poll: Duration::from_millis(100),
            terminate_grace: Duration::from_secs(2),
        }
    }
}

/// What the owner has asked of the monitor thread.
#[derive(Default)]
struct Request {
    stop: bool,
    restart: bool,
}

/// The monitor thread's inbox.
#[derive(Default)]
struct Control {
    request: Mutex<Request>,
    wake: Condvar,
}

impl Control {
    fn lock(&self) -> MutexGuard<'_, Request> {
        self.request.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ask(&self, change: impl FnOnce(&mut Request)) {
        change(&mut self.lock());
        self.wake.notify_all();
    }
}

/// A running monitor thread.
struct Monitored {
    control: Arc<Control>,
    thread: JoinHandle<()>,
}

impl Monitored {
    fn finish(self) {
        self.control.ask(|request| request.stop = true);
        let _ = self.thread.join();
    }
}

/// Supervises one `openrgb --server`, started on demand.
///
/// The server is the `config.binary --server --server-host <host>
/// --server-port <port>` process, with stdin closed and stdout and stderr
/// inherited (so they reach the journal). If the port is held by a listener
/// that is not a usable SDK server, the spawned child fails fast on the bind
/// and the restart backoff applies; there is no port hopping.
///
/// Dropping it stops the server it owns, like [`OpenRgbServer::stop`], but
/// also ends supervision of an adopted external one.
#[must_use = "dropping an OpenRgbServer stops the server it started"]
pub struct OpenRgbServer {
    config: OpenRgbConfig,
    timings: ServerTimings,
    /// `Some` from [`OpenRgbServer::ensure_running`] until it is stopped.
    monitor: Mutex<Option<Monitored>>,
    up: Arc<AtomicBool>,
    adopted: Arc<AtomicBool>,
    spawns: Arc<AtomicU64>,
}

impl OpenRgbServer {
    /// An idle supervisor for `config`. No thread, no probe, no process, no
    /// connection: nothing happens until [`OpenRgbServer::ensure_running`].
    pub fn new(config: &OpenRgbConfig, timings: ServerTimings) -> Self {
        Self {
            config: config.clone(),
            timings,
            monitor: Mutex::new(None),
            up: Arc::new(AtomicBool::new(false)),
            adopted: Arc::new(AtomicBool::new(false)),
            spawns: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Make sure a server is available. Idempotent: when supervision is
    /// already running (spawned, waiting to respawn, or adopted) it does
    /// nothing.
    ///
    /// When idle, it probes `sdk_host:sdk_port`: a server that answers the SDK
    /// handshake with at least one controller is adopted and not spawned (one
    /// with no controllers, or one that never replies within `io_timeout`, is
    /// not usable). Otherwise it spawns the server. Either way it then starts
    /// the monitor thread. The probe blocks the caller for at most a few
    /// `io_timeout`s. Never sends lighting.
    pub fn ensure_running(&self) {
        let mut slot = lock(&self.monitor);
        if slot.is_some() {
            return;
        }
        let control = Arc::new(Control::default());
        let mut monitor = Monitor {
            config: self.config.clone(),
            timings: self.timings,
            control: Arc::clone(&control),
            up: Arc::clone(&self.up),
            adopted: Arc::clone(&self.adopted),
            spawns: Arc::clone(&self.spawns),
            phase: Phase::Waiting {
                until: Instant::now(),
            },
            fast_fail: 0,
        };
        monitor.attempt(true);
        let thread = thread::spawn(move || monitor.run());
        *slot = Some(Monitored { control, thread });
    }

    /// Stop the server this supervisor started: SIGTERM, then SIGKILL after
    /// `terminate_grace`, and the child is reaped. Supervision ends and the
    /// supervisor is idle again; [`OpenRgbServer::ensure_running`] starts a
    /// fresh one. A no-op when idle. An adopted external server is not ours to kill:
    /// it is left running, but no longer watched.
    pub fn stop(&self) {
        let mut slot = lock(&self.monitor);
        if slot.is_none() {
            return;
        }
        if self.adopted.load(Ordering::SeqCst) {
            eprintln!(
                "sidewinderd: openrgb --server is an external server; leaving it running and no longer watching it"
            );
        }
        // Even an adopted server's monitor ends: it must not start our own
        // server later, while a firmware effect is showing.
        if let Some(monitor) = slot.take() {
            monitor.finish();
        }
        self.adopted.store(false, Ordering::SeqCst);
        self.up.store(false, Ordering::SeqCst);
    }

    /// Stop the current server process (SIGTERM, then SIGKILL after
    /// `terminate_grace`) so the monitor starts a fresh one after
    /// `restart_delay`. This is not counted as a failure. Called while the
    /// monitor is waiting to respawn, it respawns at once and forgets earlier
    /// failures. For an adopted external server it is a logged no-op except
    /// that the server is looked at again straight away; if it no longer
    /// answers, our own is spawned. While idle it does nothing.
    pub fn restart(&self, reason: &str) {
        let slot = lock(&self.monitor);
        let Some(monitor) = slot.as_ref() else {
            eprintln!("sidewinderd: openrgb --server restart ({reason}) ignored: not running");
            return;
        };
        eprintln!("sidewinderd: openrgb --server restarting ({reason})");
        monitor.control.ask(|request| request.restart = true);
    }

    /// True when this supervisor owns a running child, or has adopted an
    /// external server that answered its last probe. False while idle, while
    /// the child is dead or waiting to respawn.
    #[must_use]
    pub fn is_up(&self) -> bool {
        self.up.load(Ordering::SeqCst)
    }

    /// How many times a child process was spawned, over the supervisor's life.
    #[must_use]
    pub fn spawn_count(&self) -> u64 {
        self.spawns.load(Ordering::SeqCst)
    }
}

impl Drop for OpenRgbServer {
    fn drop(&mut self) {
        let monitor = lock(&self.monitor).take();
        if let Some(monitor) = monitor {
            monitor.finish();
        }
        self.up.store(false, Ordering::SeqCst);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

enum Phase {
    /// An external server answers; look at it again at `probe_at`.
    Adopted { probe_at: Instant },
    /// Our own child.
    Running { child: Child, spawned_at: Instant },
    /// No server; start one at `until`.
    Waiting { until: Instant },
}

/// The state of the monitor thread.
struct Monitor {
    config: OpenRgbConfig,
    timings: ServerTimings,
    control: Arc<Control>,
    up: Arc<AtomicBool>,
    adopted: Arc<AtomicBool>,
    spawns: Arc<AtomicU64>,
    phase: Phase,
    /// Consecutive fast failures.
    fast_fail: u32,
}

impl Monitor {
    fn run(mut self) {
        loop {
            let (stop, restart) = {
                let mut request = self.control.lock();
                (request.stop, std::mem::take(&mut request.restart))
            };
            if stop {
                break;
            }
            self.step(restart);
        }
        if let Phase::Running { child, .. } = &mut self.phase {
            terminate(child, self.timings.terminate_grace);
        }
        self.up.store(false, Ordering::SeqCst);
        self.adopted.store(false, Ordering::SeqCst);
    }

    /// One pass: act on the current phase, sleeping (interruptibly) when
    /// there is nothing to do yet.
    fn step(&mut self, restart: bool) {
        let now = Instant::now();
        let phase = std::mem::replace(&mut self.phase, Phase::Waiting { until: now });
        match phase {
            Phase::Running {
                mut child,
                spawned_at,
            } => {
                if restart {
                    terminate(&mut child, self.timings.terminate_grace);
                    self.set_up(false, false);
                    self.phase = Phase::Waiting {
                        until: Instant::now() + self.timings.restart_delay,
                    };
                    return;
                }
                match child.try_wait() {
                    Ok(Some(status)) => self.exited(status, spawned_at),
                    Ok(None) => {
                        self.phase = Phase::Running { child, spawned_at };
                        self.idle(self.timings.poll);
                    }
                    Err(error) => {
                        eprintln!("sidewinderd: cannot check openrgb --server: {error}");
                        terminate(&mut child, self.timings.terminate_grace);
                        self.set_up(false, false);
                        self.phase = Phase::Waiting {
                            until: Instant::now() + self.timings.restart_delay,
                        };
                    }
                }
            }
            Phase::Waiting { until } => {
                if restart {
                    self.fast_fail = 0;
                    self.attempt(false);
                } else if now >= until {
                    self.attempt(false);
                } else {
                    self.phase = Phase::Waiting { until };
                    self.idle(until - now);
                }
            }
            Phase::Adopted { probe_at } => {
                if restart || now >= probe_at {
                    self.attempt(false);
                } else {
                    self.phase = Phase::Adopted { probe_at };
                    self.idle(probe_at - now);
                }
            }
        }
    }

    /// Adopt a working external server, or else spawn our own.
    fn attempt(&mut self, announce: bool) {
        let was_adopted = self.adopted.load(Ordering::SeqCst);
        if probe(&self.config) {
            if announce || !was_adopted {
                eprintln!(
                    "sidewinderd: using the existing OpenRGB SDK server on {}:{}",
                    self.config.sdk_host, self.config.sdk_port
                );
            }
            self.fast_fail = 0;
            self.set_up(true, true);
            self.phase = Phase::Adopted {
                probe_at: Instant::now() + self.timings.backoff_delay,
            };
            return;
        }
        let spawned = Command::new(&self.config.binary)
            .arg("--server")
            .arg("--server-host")
            .arg(&self.config.sdk_host)
            .arg("--server-port")
            .arg(self.config.sdk_port.to_string())
            .stdin(Stdio::null())
            .spawn();
        match spawned {
            Ok(child) => {
                self.spawns.fetch_add(1, Ordering::SeqCst);
                self.set_up(true, false);
                self.phase = Phase::Running {
                    child,
                    spawned_at: Instant::now(),
                };
            }
            Err(error) => {
                eprintln!(
                    "sidewinderd: cannot start {} --server: {error}",
                    self.config.binary.display()
                );
                self.set_up(false, false);
                self.fast_fail += 1;
                self.phase = Phase::Waiting {
                    until: Instant::now() + self.retry_delay(),
                };
            }
        }
    }

    /// Our child exited by itself: log it, count fast failures, schedule the
    /// respawn.
    fn exited(&mut self, status: ExitStatus, spawned_at: Instant) {
        self.set_up(false, false);
        eprintln!(
            "sidewinderd: openrgb --server exited (code={:?} signal={:?})",
            status.code(),
            status.signal()
        );
        if !status.success() && spawned_at.elapsed() < self.timings.fast_exit {
            self.fast_fail += 1;
        } else {
            self.fast_fail = 0;
        }
        let delay = self.retry_delay();
        if self.fast_fail == FAST_FAIL_LIMIT {
            eprintln!(
                "sidewinderd: openrgb --server exited fast {FAST_FAIL_LIMIT}x; backing off to {delay:?} retries"
            );
        }
        self.phase = Phase::Waiting {
            until: Instant::now() + delay,
        };
    }

    fn retry_delay(&self) -> Duration {
        if self.fast_fail >= FAST_FAIL_LIMIT {
            self.timings.backoff_delay
        } else {
            self.timings.restart_delay
        }
    }

    fn set_up(&self, up: bool, adopted: bool) {
        self.adopted.store(adopted, Ordering::SeqCst);
        self.up.store(up, Ordering::SeqCst);
    }

    /// Sleep up to `timeout`, waking early for a stop or restart request.
    fn idle(&self, timeout: Duration) {
        let request = self.control.lock();
        if request.stop || request.restart {
            return;
        }
        let _ = self
            .control
            .wake
            .wait_timeout(request, timeout)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

/// True when something at the configured address answers the SDK handshake
/// with at least one controller. A server with none, one that never replies
/// and one that is not an SDK server at all are all unusable.
fn probe(config: &OpenRgbConfig) -> bool {
    let mut client = SdkClient::new(config.sdk_host.clone(), config.sdk_port, config.io_timeout);
    client
        .connected_controller_count()
        .is_ok_and(|count| count > 0)
}

/// SIGTERM, then SIGKILL after `grace`; always reaps the child.
fn terminate(child: &mut Child, grace: Duration) {
    if let Some(pid) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
        // The child is not reaped yet, so its pid cannot belong to anyone else.
        let _ = kill_process(pid, Signal::TERM);
    }
    let deadline = Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) => {}
            Err(_) => break,
        }
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        thread::sleep(TERMINATE_POLL.min(deadline - now));
    }
    let _ = child.kill();
    let _ = child.wait();
}
