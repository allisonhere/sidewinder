// SPDX-License-Identifier: GPL-2.0-or-later
//! `sidewinderd`: the sidewinder daemon.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use clap::{Parser, ValueEnum};
use sidewinder_backend::{Backend, OpenRgbBackend, OpenRgbConfig, OpenRgbServer, ServerTimings};
use sidewinderd::{
    Daemon, DryRun, Options, Persistence, Presence, ServerControl, Source, Watcher, bind, serve,
};

#[derive(Clone, Copy, ValueEnum)]
enum BackendKind {
    /// Talk to the keyboard through OpenRGB.
    Openrgb,
    /// Send nothing; report what would be sent.
    DryRun,
}

/// Owns the keyboard, streams software effects and keeps the saved profiles.
/// After it starts, nothing is sent to the keyboard until a client asks.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// How to reach the keyboard.
    #[arg(long, value_enum, default_value = "openrgb")]
    backend: BackendKind,
    /// Socket to listen on [default: $XDG_RUNTIME_DIR/sidewinder.sock].
    #[arg(long)]
    socket: Option<PathBuf>,
    /// Profile file [default: ~/.config/sidewinder/profiles.json].
    #[arg(long)]
    profiles: Option<PathBuf>,
    /// The OpenRGB binary (openrgb backend).
    #[arg(long)]
    openrgb: Option<PathBuf>,
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("sidewinderd: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<(), String> {
    // The keyboard that is plugged in, or the first definition when none is.
    let device = sidewinder_devices::detect(std::path::Path::new(sidewinder_devices::SYSFS_USB));
    let mut options = Options::default();
    let mut server: Option<Arc<OpenRgbServer>> = None;
    let backend: Box<dyn Backend> = match args.backend {
        BackendKind::DryRun => Box::new(DryRun::default()),
        BackendKind::Openrgb => {
            let mut config = OpenRgbConfig::default();
            if let Some(binary) = args.openrgb {
                config.binary = binary;
            }
            // The server is created idle: starting OpenRGB can reset the
            // keyboard's lighting, so it only starts when frames are sent.
            server = Some(Arc::new(OpenRgbServer::new(
                &config,
                ServerTimings::default(),
            )));
            options.presence = Presence::Usb(sidewinder_devices::SYSFS_USB.into());
            Box::new(OpenRgbBackend::new(config))
        }
    };

    let store = sidewinder_profiles::Store::new(
        args.profiles
            .unwrap_or_else(sidewinder_profiles::Store::default_path),
    );
    let (persistence, profiles) =
        Persistence::open(store, Some(&sidewinder_profiles::legacy_path()));

    let socket = args.socket.unwrap_or_else(sidewinder_ipc::socket_path);
    let listener =
        bind(&socket).map_err(|e| format!("cannot listen on {}: {e}", socket.display()))?;

    let shutdown = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, Arc::clone(&shutdown))
            .map_err(|e| format!("cannot watch signals: {e}"))?;
    }

    let mut daemon = Daemon::new(device, backend, profiles, persistence, options);
    if let Some(server) = &server {
        daemon = daemon.with_server(Arc::clone(server) as Arc<dyn ServerControl>);
    }
    let daemon = Arc::new(daemon);

    // Housekeeping: recover a dead stream, check the server still sees the keyboard.
    let ticker = {
        let daemon = Arc::clone(&daemon);
        let shutdown = Arc::clone(&shutdown);
        std::thread::spawn(move || {
            let mut slept = Duration::ZERO;
            while !shutdown.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(100));
                slept += Duration::from_millis(100);
                if slept >= Duration::from_secs(3) {
                    slept = Duration::ZERO;
                    daemon.tick();
                }
            }
        })
    };
    // A re-enumerating keyboard or a resume from sleep makes a running server stale.
    let watcher = server.as_ref().map(|_| {
        let daemon = Arc::clone(&daemon);
        Watcher::start(
            &Source::system(),
            Duration::from_secs(5),
            Duration::from_secs(60),
            Duration::from_secs(10),
            move |why| daemon.recover(why),
        )
    });
    eprintln!(
        "sidewinderd: listening on {}; nothing is sent to the keyboard until a client asks",
        socket.display()
    );
    let served = serve(&daemon, &listener, &shutdown);
    // Whatever ended the server, everything else must end too, and a recovery
    // in progress must give up instead of holding the shutdown for minutes.
    shutdown.store(true, Ordering::Release);
    daemon.request_stop();
    drop(watcher);
    let _ = ticker.join();
    daemon.shutdown();
    // Best effort: a leftover socket is replaced on the next start anyway.
    let _ = std::fs::remove_file(&socket);
    served.map_err(|e| format!("the socket failed: {e}"))
}
