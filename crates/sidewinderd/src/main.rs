// SPDX-License-Identifier: GPL-2.0-or-later
//! `sidewinderd`: the sidewinder daemon.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use clap::{Parser, ValueEnum};
use sidewinder_backend::{Backend, OpenRgbBackend, OpenRgbConfig};
use sidewinderd::{Daemon, DryRun, Options, Persistence, bind, serve};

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
    let device = sidewinder_devices::builtin()
        .first()
        .ok_or("no device definitions are built in")?;
    let backend: Box<dyn Backend> = match args.backend {
        BackendKind::DryRun => Box::new(DryRun::default()),
        BackendKind::Openrgb => {
            let mut config = OpenRgbConfig::default();
            if let Some(binary) = args.openrgb {
                config.binary = binary;
            }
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

    let daemon = Arc::new(Daemon::new(
        device,
        backend,
        profiles,
        persistence,
        Options::default(),
    ));
    eprintln!(
        "sidewinderd: listening on {}; nothing is sent to the keyboard until a client asks",
        socket.display()
    );
    let served = serve(&daemon, &listener, &shutdown);
    daemon.shutdown();
    // Best effort: a leftover socket is replaced on the next start anyway.
    let _ = std::fs::remove_file(&socket);
    served.map_err(|e| format!("the socket failed: {e}"))
}
