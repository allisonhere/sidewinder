// SPDX-License-Identifier: GPL-2.0-or-later
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use sidewinder_core::DeviceDef;
use sidewinder_engine::{Frame, Settings};

use crate::sdk::SdkClient;
use crate::{Backend, BackendError, DeviceInfo, firmware_args};

/// How often a running command is checked for having finished.
const POLL: Duration = Duration::from_millis(10);
/// How long to wait for a finished command's output after it exits. Only a
/// grandchild that kept the pipes open makes this matter.
const OUTPUT_GRACE: Duration = Duration::from_millis(500);

/// Where and how to reach OpenRGB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRgbConfig {
    /// The `openrgb` executable, run once per firmware effect.
    pub binary: PathBuf,
    /// Host of the OpenRGB SDK server that receives frames.
    pub sdk_host: String,
    /// Port of the OpenRGB SDK server.
    pub sdk_port: u16,
    /// How long one `openrgb` command may run before it is killed.
    pub command_timeout: Duration,
    /// How long one SDK connect, read or write may block.
    pub io_timeout: Duration,
}

impl Default for OpenRgbConfig {
    /// `$HOME/Projects/OpenRGB/build/openrgb` when that build exists, else
    /// `openrgb` from `PATH`; the SDK server on `127.0.0.1:6742`, a 12 second
    /// command timeout and a 3 second I/O timeout.
    fn default() -> Self {
        let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
        let local_build = home.join("Projects/OpenRGB/build/openrgb");
        Self {
            binary: if local_build.is_file() {
                local_build
            } else {
                PathBuf::from("openrgb")
            },
            sdk_host: "127.0.0.1".to_owned(),
            sdk_port: 6742,
            command_timeout: Duration::from_secs(12),
            io_timeout: Duration::from_secs(3),
        }
    }
}

/// A [`Backend`] on top of OpenRGB. Firmware effects run the `openrgb`
/// command line; frames and detection use the SDK server. Creating one does
/// nothing: no process is started and no connection is made until a call asks.
pub struct OpenRgbBackend {
    binary: PathBuf,
    command_timeout: Duration,
    sdk: SdkClient,
}

impl OpenRgbBackend {
    /// A backend for `config`. Nothing is run or connected yet.
    #[must_use]
    pub fn new(config: OpenRgbConfig) -> Self {
        Self {
            binary: config.binary,
            command_timeout: config.command_timeout,
            sdk: SdkClient::new(config.sdk_host, config.sdk_port, config.io_timeout),
        }
    }
}

fn openrgb_name(device: &DeviceDef) -> Result<&str, BackendError> {
    device.openrgb_name.as_deref().ok_or_else(|| {
        BackendError::Unsupported(format!(
            "device `{}` has no OpenRGB name to look it up by",
            device.id
        ))
    })
}

impl Backend for OpenRgbBackend {
    fn detect(&mut self, device: &DeviceDef) -> Result<DeviceInfo, BackendError> {
        let controller = self.sdk.find(openrgb_name(device)?)?;
        Ok(DeviceInfo {
            name: controller.name,
        })
    }

    /// Runs `openrgb --noautoconnect --device <name> …`. `--noautoconnect`
    /// makes OpenRGB detect the hardware itself instead of handing the command
    /// to a long-running `openrgb --server`, whose device handle can go stale
    /// after a USB re-enumeration while still reporting success.
    fn apply_firmware(
        &mut self,
        device: &DeviceDef,
        settings: &Settings,
    ) -> Result<(), BackendError> {
        let mut args = vec!["--noautoconnect".to_owned()];
        args.extend(firmware_args(device, settings)?);
        run_command(&self.binary, &args, self.command_timeout)
    }

    fn send_frame(&mut self, device: &DeviceDef, frame: &Frame) -> Result<(), BackendError> {
        self.sdk.update_leds(openrgb_name(device)?, frame.cells())
    }
}

/// Run `binary` with `args` and wait at most `timeout`. A command still running
/// then is killed and reaped.
fn run_command(binary: &Path, args: &[String], timeout: Duration) -> Result<(), BackendError> {
    let what = std::iter::once(binary.display().to_string())
        .chain(args.iter().map(|arg| {
            if arg.contains(' ') {
                format!("{arg:?}")
            } else {
                arg.clone()
            }
        }))
        .collect::<Vec<_>>()
        .join(" ");
    let mut child = Command::new(binary)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| BackendError::Io(format!("cannot run {}: {e}", binary.display())))?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());

    let status = match wait_for(&mut child, timeout) {
        Ok(Some(status)) => status,
        Ok(None) => {
            return Err(BackendError::Timeout(format!(
                "{what} did not finish within {timeout:?} and was killed"
            )));
        }
        Err(e) => return Err(BackendError::Io(format!("cannot wait for {what}: {e}"))),
    };
    // stdout is read only so the command never blocks writing it.
    drop(stdout);
    if status.success() {
        return Ok(());
    }
    Err(BackendError::CommandFailed {
        what,
        exit_code: status.code(),
        stderr: stderr
            .recv_timeout(OUTPUT_GRACE)
            .unwrap_or_default()
            .trim()
            .to_owned(),
    })
}

/// Poll until the child exits. `None` means the timeout passed; the child has
/// then been killed and reaped.
fn wait_for(
    child: &mut Child,
    timeout: Duration,
) -> std::io::Result<Option<std::process::ExitStatus>> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            return Ok(None);
        }
        thread::sleep(POLL);
    }
}

/// Read a pipe to its end on a helper thread, so a chatty command cannot fill
/// the pipe and stall. The text arrives on the returned channel.
fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> mpsc::Receiver<String> {
    let (send, receive) = mpsc::channel();
    if let Some(mut pipe) = pipe {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            // A read error just ends the output early.
            let _ = pipe.read_to_end(&mut bytes);
            let _ = send.send(String::from_utf8_lossy(&bytes).into_owned());
        });
    }
    receive
}
