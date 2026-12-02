// SPDX-License-Identifier: GPL-2.0-or-later
//! `sidewinderctl`: talk to the sidewinder daemon from a terminal or a script.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use sidewinder_ipc::{OverridesWire, Request, Response, SettingsWire};

/// Control the keyboard through sidewinderd.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Daemon socket [default: $XDG_RUNTIME_DIR/sidewinder.sock].
    #[arg(long, global = true)]
    socket: Option<PathBuf>,
    /// Print the daemon's answer as JSON.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show the daemon and keyboard state. Sends nothing to the keyboard.
    Status,
    /// List the saved profiles. Sends nothing to the keyboard.
    Profiles,
    /// Look for a new release and install it. Needs no daemon and sends nothing
    /// to the keyboard; installing restarts sidewinderd.
    Update {
        /// Only say whether a new release exists.
        #[arg(long)]
        check: bool,
    },
    /// Apply a saved profile, by id or name.
    ApplyProfile {
        /// Profile id or name.
        profile: String,
    },
    /// Apply an effect, for example `apply static --colour 00aaff`.
    Apply {
        /// Effect id: static, breathing, spectrum, wave, reactive, starlight,
        /// rainbow-vertical or direct.
        effect: String,
        /// Brightness in percent (35 or more).
        #[arg(long, default_value_t = 65)]
        brightness: u8,
        /// First colour as hex, for effects that take one.
        #[arg(long)]
        colour: Option<String>,
        /// Second colour as hex.
        #[arg(long)]
        colour2: Option<String>,
        /// Speed in percent.
        #[arg(long)]
        speed: Option<i64>,
        /// Direction: left or right.
        #[arg(long)]
        direction: Option<String>,
        /// Paint one key, for the `direct` effect: ROW,COL=HEX (repeatable),
        /// for example `--key 2,5=ff0000`.
        #[arg(long = "key", value_name = "ROW,COL=HEX")]
        keys: Vec<String>,
        /// Set one underglow LED: SIDE:INDEX=HEX (repeatable), for example
        /// `--underglow right:3=00ff00`.
        #[arg(long = "underglow", value_name = "SIDE:INDEX=HEX")]
        underglow: Vec<String>,
    },
}

fn main() -> ExitCode {
    let args = Args::parse();
    let socket = args.socket.unwrap_or_else(sidewinder_ipc::socket_path);
    let request = match args.command {
        Command::Status => Request::Status,
        Command::Profiles => Request::Profiles,
        Command::Update { check } => return update(check),
        Command::ApplyProfile { profile } => Request::ApplyProfile { profile },
        Command::Apply {
            effect,
            brightness,
            colour,
            colour2,
            speed,
            direction,
            keys,
            underglow,
        } => {
            let mut params = std::collections::BTreeMap::new();
            let mut put = |id: &str, value: Value| {
                params.insert(id.to_owned(), value);
            };
            if let Some(c) = colour {
                put("colour", json!(normalise_hex(&c)));
            }
            if let Some(c) = colour2 {
                put("colour2", json!(normalise_hex(&c)));
            }
            if let Some(s) = speed {
                put("speed", json!(s));
            }
            if let Some(d) = direction {
                put("direction", json!(d));
            }
            let mut overrides = OverridesWire::default();
            for (list, target) in [
                (&keys, &mut overrides.keys),
                (&underglow, &mut overrides.underglow),
            ] {
                for item in list {
                    match split_paint(item) {
                        Ok((place, colour)) => {
                            target.insert(place, colour);
                        }
                        Err(why) => {
                            eprintln!("sidewinderctl: {why}");
                            return ExitCode::from(2);
                        }
                    }
                }
            }
            Request::Apply {
                settings: SettingsWire {
                    effect,
                    brightness,
                    params,
                },
                overrides,
            }
        }
    };

    // An apply re-detects and can take a few seconds.
    let answer = match sidewinder_ipc::request(&socket, &request, Duration::from_secs(20)) {
        Ok(answer) => answer,
        Err(e) => {
            eprintln!(
                "sidewinderctl: cannot reach sidewinderd at {} ({e}). Is it running?",
                socket.display()
            );
            return ExitCode::FAILURE;
        }
    };
    if args.json {
        println!("{}", serde_json::to_string(&answer).unwrap_or_default());
    } else {
        print_human(&answer);
    }
    match answer {
        Response::Error { .. } => ExitCode::FAILURE,
        _ => ExitCode::SUCCESS,
    }
}

/// Split `2,5=ff0000` into the place and its colour.
/// `sidewinderctl update`: report, and unless `check_only`, install.
fn update(check_only: bool) -> ExitCode {
    use sidewinder_update::{CURRENT, InstallKind, Updater, install_kind};

    let current = semver::Version::parse(CURRENT).expect("the crate version is semver");
    let updater = Updater::github();
    let release = match updater.check(&current) {
        Ok(Some(release)) => release,
        Ok(None) => {
            println!("sidewinder {current} is up to date.");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("sidewinderctl: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "sidewinder {} is available (you have {current}): {}",
        release.version, release.page
    );
    if check_only {
        return ExitCode::SUCCESS;
    }
    match install_kind() {
        InstallKind::User => {}
        InstallKind::Packaged => {
            println!("This copy came from a package: update it with your package manager.");
            return ExitCode::SUCCESS;
        }
        InstallKind::Source => {
            println!("This copy was built from source: git pull, then scripts/install.sh.");
            return ExitCode::SUCCESS;
        }
    }
    println!("Downloading and installing...");
    match updater.install(&release) {
        Ok(()) => {
            println!(
                "Installed {}. Reopen the window to use it.",
                release.version
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("sidewinderctl: {e}");
            ExitCode::FAILURE
        }
    }
}

fn split_paint(item: &str) -> Result<(String, sidewinder_core::Rgb), String> {
    let (place, hex) = item
        .split_once('=')
        .ok_or_else(|| format!("`{item}` should look like PLACE=HEX"))?;
    let colour = normalise_hex(hex)
        .parse()
        .map_err(|e| format!("`{hex}` is not a colour: {e}"))?;
    Ok((place.to_owned(), colour))
}

/// Accept `00aaff` as well as `#00aaff`.
fn normalise_hex(text: &str) -> String {
    if text.starts_with('#') {
        text.to_owned()
    } else {
        format!("#{text}")
    }
}

fn print_human(answer: &Response) {
    match answer {
        Response::Status(status) => {
            match &status.device {
                Some(device) => println!(
                    "{}: {}",
                    device.name,
                    if device.connected {
                        "found"
                    } else {
                        "not found"
                    }
                ),
                None => println!("No keyboard configured."),
            }
            match &status.last_applied {
                Some(settings) => println!(
                    "Last applied: {} at {}%{}",
                    settings.effect,
                    settings.brightness,
                    status
                        .active_profile
                        .as_deref()
                        .map(|p| format!(" (profile {p})"))
                        .unwrap_or_default()
                ),
                None => println!("Nothing applied since the daemon started."),
            }
            if let Some(effect) = &status.streaming {
                println!("Streaming {effect}.");
            }
        }
        Response::Applied { effect } => println!("Applied {effect}."),
        Response::Profiles { profiles, active } => {
            for profile in profiles {
                let mark = if active.as_deref() == Some(profile.id.as_str()) {
                    '*'
                } else {
                    ' '
                };
                println!(
                    "{mark} {:<10} {}  ({} at {}%)",
                    profile.id, profile.name, profile.settings.effect, profile.settings.brightness
                );
            }
        }
        Response::Done => println!("Done."),
        Response::Error { message, .. } => eprintln!("sidewinderctl: {message}"),
    }
}
