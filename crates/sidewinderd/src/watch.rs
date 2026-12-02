// SPDX-License-Identifier: GPL-2.0-or-later
//! Notices the events that make a long-lived OpenRGB handle go stale: a Razer
//! USB device re-enumerating (a dock unplugged and plugged, a USB reset) and
//! the system resuming from sleep. OpenRGB's protocol is fire and forget, so
//! staleness cannot be seen directly; its causes can. A dock that re-enumerates
//! a dozen devices must cause one reaction, so events are settled first.
//!
//! This is a port of `reenumeration-watch.mjs` of the Node daemon.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Razer's USB vendor id as udev prints it.
const RAZER_VENDOR_ID: &str = "1532";

/// What a line of watched output means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `udevadm monitor --property` output: blocks of `KEY=value` lines, one
    /// block per event, separated by a blank line.
    Udev,
    /// `gdbus monitor` output of logind.
    Logind,
}

/// A command whose output is watched.
#[derive(Debug, Clone)]
pub struct Source {
    /// Program to run.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// How to read its output.
    pub kind: Kind,
}

impl Source {
    /// The two sources of a desktop Linux system: udev for USB changes and logind
    /// for sleep and resume.
    #[must_use]
    pub fn system() -> Vec<Self> {
        let own = |s: &[&str]| s.iter().map(|a| (*a).to_owned()).collect();
        vec![
            Self {
                program: "udevadm".to_owned(),
                args: own(&["monitor", "--udev", "--property", "--subsystem-match=usb"]),
                kind: Kind::Udev,
            },
            Self {
                program: "gdbus".to_owned(),
                args: own(&["monitor", "--system", "--dest", "org.freedesktop.login1"]),
                kind: Kind::Logind,
            },
        ]
    }
}

/// Collects the `KEY=value` lines of udev events.
#[derive(Debug, Default)]
pub struct UdevParser {
    props: BTreeMap<String, String>,
}

impl UdevParser {
    /// Feed one line. Returns the finished event when a blank line ends it.
    pub fn line(&mut self, line: &str) -> Option<BTreeMap<String, String>> {
        if line.trim().is_empty() {
            let done = std::mem::take(&mut self.props);
            return (!done.is_empty()).then_some(done);
        }
        if let Some((key, value)) = line.split_once('=')
            && !key.is_empty()
        {
            self.props.insert(key.to_owned(), value.to_owned());
        }
        None
    }
}

/// A Razer USB device was added or removed. Returns why, for the log.
#[must_use]
pub fn razer_usb_change(props: &BTreeMap<String, String>) -> Option<String> {
    let get = |k: &str| props.get(k).map(String::as_str);
    let action = get("ACTION")?;
    (get("SUBSYSTEM") == Some("usb")
        && get("ID_VENDOR_ID") == Some(RAZER_VENDOR_ID)
        && matches!(action, "add" | "remove"))
    .then(|| {
        format!(
            "Razer USB device {action} ({})",
            get("ID_MODEL_ID").unwrap_or("?")
        )
    })
}

/// logind says the system came back from sleep: `PrepareForSleep (false,)`.
/// `(true,)` is the announcement that it is going down, which is not an event.
#[must_use]
pub fn is_resume_signal(line: &str) -> bool {
    line.contains("PrepareForSleep") && (line.contains("(false,") || line.contains("(false)"))
}

/// Turns a burst of events into one reaction once things have been quiet.
#[derive(Debug)]
pub struct Settle {
    quiet: Duration,
    min_gap: Duration,
    pending: Option<(Instant, String)>,
    last_fired: Option<Instant>,
}

impl Settle {
    /// React after `quiet` without new events, and never twice within `min_gap`.
    #[must_use]
    pub fn new(quiet: Duration, min_gap: Duration) -> Self {
        Self {
            quiet,
            min_gap,
            pending: None,
            last_fired: None,
        }
    }

    /// An event happened at `now`. Each one restarts the quiet period.
    pub fn event(&mut self, now: Instant, why: String) {
        self.pending = Some((now, why));
    }

    /// The moment the pending event settles, if one is pending.
    #[must_use]
    pub fn due(&self) -> Option<Instant> {
        self.pending.as_ref().map(|(at, _)| *at + self.quiet)
    }

    /// If the pending event has settled by `now`, take it. An event that
    /// settles inside the minimum gap after the last reaction is dropped.
    pub fn take(&mut self, now: Instant) -> Option<String> {
        let (at, _) = self.pending.as_ref()?;
        if now < *at + self.quiet {
            return None;
        }
        let (_, why) = self.pending.take()?;
        if self
            .last_fired
            .is_some_and(|last| now < last + self.min_gap)
        {
            return None;
        }
        self.last_fired = Some(now);
        Some(why)
    }
}

/// Runs the sources and calls back once an event has settled. A source that
/// ends (a restarted D-Bus, a crashed `udevadm`) is started again after
/// `respawn`, so events do not stop silently. Dropping the watcher stops the
/// commands.
pub struct Watcher {
    stop: Arc<AtomicBool>,
    children: Vec<Arc<Mutex<Option<Child>>>>,
    events: Sender<Message>,
    threads: Vec<JoinHandle<()>>,
}

enum Message {
    Event(String),
    Stop,
}

impl Watcher {
    /// Start watching. A source that cannot start is reported and tried again
    /// later: the daemon still works without a watcher, it just reacts to fewer
    /// events.
    pub fn start(
        sources: &[Source],
        quiet: Duration,
        min_gap: Duration,
        respawn: Duration,
        on_settled: impl Fn(&str) + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel::<Message>();
        let stop = Arc::new(AtomicBool::new(false));
        let mut children = Vec::new();
        let mut threads = Vec::new();
        for source in sources {
            let slot: Arc<Mutex<Option<Child>>> = Arc::default();
            children.push(Arc::clone(&slot));
            let (source, tx, stop) = (source.clone(), tx.clone(), Arc::clone(&stop));
            threads.push(thread::spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    run_source(&source, &slot, &tx);
                    if !sleep_unless(&stop, respawn) {
                        return;
                    }
                }
            }));
        }
        threads.push(thread::spawn(move || {
            let mut settle = Settle::new(quiet, min_gap);
            loop {
                let wait = settle.due().map_or(Duration::from_secs(3600), |due| {
                    due.saturating_duration_since(Instant::now())
                });
                match rx.recv_timeout(wait) {
                    Ok(Message::Event(why)) => settle.event(Instant::now(), why),
                    Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {
                        if let Some(why) = settle.take(Instant::now()) {
                            on_settled(&why);
                        }
                    }
                }
            }
        }));
        Self {
            stop,
            children,
            events: tx,
            threads,
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // A send error only means the thread already ended.
        let _ = self.events.send(Message::Stop);
        for slot in &self.children {
            if let Some(mut child) = lock(slot).take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Run one source until its output ends.
fn run_source(source: &Source, slot: &Mutex<Option<Child>>, tx: &Sender<Message>) {
    let spawned = Command::new(&source.program)
        .args(&source.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => {
            eprintln!(
                "sidewinderd: cannot watch with {}: {e}; some events will be missed",
                source.program
            );
            return;
        }
    };
    let Some(out) = child.stdout.take() else {
        return;
    };
    *lock(slot) = Some(child);
    read_events(out, source.kind, tx);
    // The source ended on its own, or Drop already took and killed it.
    if let Some(mut child) = lock(slot).take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Sleep for `duration` in short slices. False if `stop` was set meanwhile.
fn sleep_unless(stop: &AtomicBool, duration: Duration) -> bool {
    let end = Instant::now() + duration;
    loop {
        if stop.load(Ordering::Acquire) {
            return false;
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        thread::sleep(left.min(Duration::from_millis(25)));
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn read_events(out: impl std::io::Read, kind: Kind, tx: &Sender<Message>) {
    let mut parser = UdevParser::default();
    for line in BufReader::new(out).lines().map_while(Result::ok) {
        let why = match kind {
            Kind::Udev => parser
                .line(&line)
                .and_then(|props| razer_usb_change(&props)),
            Kind::Logind => is_resume_signal(&line).then(|| "resumed from sleep".to_owned()),
        };
        if let Some(why) = why
            && tx.send(Message::Event(why)).is_err()
        {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    fn event(lines: &[&str]) -> Option<BTreeMap<String, String>> {
        let mut parser = UdevParser::default();
        let mut last = None;
        for line in lines {
            last = parser.line(line).or(last);
        }
        last
    }

    #[test]
    fn a_razer_usb_add_or_remove_is_an_event_and_nothing_else_is() {
        let razer = |action: &str, vendor: &str, subsystem: &str| {
            event(&[
                &format!("ACTION={action}"),
                &format!("SUBSYSTEM={subsystem}"),
                &format!("ID_VENDOR_ID={vendor}"),
                "ID_MODEL_ID=02b3",
                "",
            ])
            .and_then(|p| razer_usb_change(&p))
        };
        assert_eq!(
            razer("add", "1532", "usb").as_deref(),
            Some("Razer USB device add (02b3)")
        );
        assert!(razer("remove", "1532", "usb").is_some());
        assert!(
            razer("bind", "1532", "usb").is_none(),
            "only add and remove"
        );
        assert!(
            razer("add", "046d", "usb").is_none(),
            "other vendors are not ours"
        );
        assert!(razer("add", "1532", "input").is_none());
    }

    #[test]
    fn the_udev_parser_splits_events_at_blank_lines_and_keeps_equals_in_values() {
        let mut parser = UdevParser::default();
        assert!(parser.line("ACTION=add").is_none());
        assert!(parser.line("DEVLINKS=/a=b").is_none());
        let first = parser.line("").expect("a finished event");
        assert_eq!(first["DEVLINKS"], "/a=b");
        assert!(parser.line("").is_none(), "an empty block is not an event");
        assert!(parser.line("ACTION=remove").is_none());
        assert_eq!(parser.line("").unwrap()["ACTION"], "remove");
    }

    #[test]
    fn only_the_resume_half_of_the_sleep_signal_counts() {
        let line = |arg: &str| {
            format!(
                "/org/freedesktop/login1: org.freedesktop.login1.Manager.PrepareForSleep ({arg},)"
            )
        };
        assert!(is_resume_signal(&line("false")));
        assert!(
            !is_resume_signal(&line("true")),
            "going down is not an event"
        );
        assert!(!is_resume_signal("something else (false,)"));
    }

    #[test]
    fn a_burst_settles_into_one_reaction_and_close_reactions_are_dropped() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let mut settle = Settle::new(s(5), s(60));
        settle.event(t0, "first".to_owned());
        settle.event(t0 + s(3), "second".to_owned());
        assert!(
            settle.take(t0 + s(7)).is_none(),
            "each event restarts the quiet period"
        );
        assert_eq!(settle.take(t0 + s(8)).as_deref(), Some("second"));
        assert!(settle.take(t0 + s(9)).is_none(), "one reaction per burst");

        settle.event(t0 + s(20), "soon after".to_owned());
        assert!(
            settle.take(t0 + s(30)).is_none(),
            "inside the minimum gap it is dropped"
        );
        settle.event(t0 + s(100), "later".to_owned());
        assert_eq!(settle.take(t0 + s(106)).as_deref(), Some("later"));
    }

    #[test]
    fn a_watched_command_that_prints_an_event_triggers_the_callback_once() {
        let script = "printf 'ACTION=add\\nSUBSYSTEM=usb\\nID_VENDOR_ID=1532\\nID_MODEL_ID=02b3\\n\\n\
                      ACTION=remove\\nSUBSYSTEM=usb\\nID_VENDOR_ID=1532\\nID_MODEL_ID=02b3\\n\\n'; sleep 5";
        let sources = [Source {
            program: "sh".to_owned(),
            args: vec!["-c".to_owned(), script.to_owned()],
            kind: Kind::Udev,
        }];
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let watcher = Watcher::start(
            &sources,
            Duration::from_millis(100),
            Duration::from_secs(60),
            Duration::from_secs(60),
            move |why| sink.lock().unwrap().push(why.to_owned()),
        );
        let start = Instant::now();
        while seen.lock().unwrap().is_empty() {
            assert!(start.elapsed() < Duration::from_secs(5), "no callback");
            thread::sleep(Duration::from_millis(10));
        }
        thread::sleep(Duration::from_millis(300));
        assert_eq!(
            seen.lock().unwrap().len(),
            1,
            "the two events were one burst"
        );
        drop(watcher);
    }

    #[test]
    fn a_source_that_ends_is_started_again() {
        let dir = tempfile::tempdir().unwrap();
        let runs = dir.path().join("runs");
        // Prints one event and exits, like a watcher whose bus restarted.
        let script = format!(
            "echo x >> {}; printf 'ACTION=add\\nSUBSYSTEM=usb\\nID_VENDOR_ID=1532\\nID_MODEL_ID=02b3\\n\\n'",
            runs.display()
        );
        let sources = [Source {
            program: "sh".to_owned(),
            args: vec!["-c".to_owned(), script],
            kind: Kind::Udev,
        }];
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let watcher = Watcher::start(
            &sources,
            Duration::from_millis(20),
            Duration::ZERO,
            Duration::from_millis(30),
            move |why| sink.lock().unwrap().push(why.to_owned()),
        );
        let start = Instant::now();
        while std::fs::read_to_string(&runs).map_or(0, |t| t.lines().count()) < 3 {
            assert!(start.elapsed() < Duration::from_secs(5), "never restarted");
            thread::sleep(Duration::from_millis(10));
        }
        drop(watcher);
        assert!(seen.lock().unwrap().len() >= 2, "events kept arriving");
        let after = std::fs::read_to_string(&runs).unwrap().lines().count();
        thread::sleep(Duration::from_millis(150));
        assert_eq!(
            std::fs::read_to_string(&runs).unwrap().lines().count(),
            after,
            "no restarts after the watcher is dropped"
        );
    }
}
