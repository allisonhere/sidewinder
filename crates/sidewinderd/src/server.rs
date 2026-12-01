// SPDX-License-Identifier: GPL-2.0-or-later
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use sidewinder_ipc::{ErrorCode, MAX_LINE, Request, Response};

use crate::Daemon;

/// How long a silent client may hold a connection open.
const IDLE: Duration = Duration::from_secs(60);

/// Listen on `path`, owner only. A leftover socket from a crashed daemon is
/// replaced; one that still answers means a daemon is already running.
///
/// # Errors
/// Another daemon owns the socket, or it cannot be created.
pub fn bind(path: &Path) -> io::Result<UnixListener> {
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                format!(
                    "another sidewinderd is already listening on {}",
                    path.display()
                ),
            ));
        }
        std::fs::remove_file(path)?;
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Serve requests until `shutdown` is set. One thread per connection.
///
/// # Errors
/// The listener fails.
pub fn serve(
    daemon: &Arc<Daemon>,
    listener: &UnixListener,
    shutdown: &AtomicBool,
) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    while !shutdown.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => {
                let daemon = Arc::clone(daemon);
                thread::spawn(move || {
                    if let Err(e) = connection(&daemon, stream) {
                        eprintln!("sidewinderd: connection ended: {e}");
                    }
                });
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn connection(daemon: &Daemon, stream: UnixStream) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(IDLE))?;
    stream.set_write_timeout(Some(IDLE))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;
    loop {
        let mut line = Vec::new();
        let read = reader
            .by_ref()
            .take(MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut line)?;
        if read == 0 {
            return Ok(());
        }
        if line.len() > MAX_LINE {
            // The rest of the line is unread; the stream cannot be resynchronised.
            send(&mut writer, &invalid("The request is too long."))?;
            return Ok(());
        }
        let response = match serde_json::from_slice::<Request>(&line) {
            Ok(request) => daemon.handle(request),
            Err(e) => invalid(&format!("The request was not understood: {e}")),
        };
        send(&mut writer, &response)?;
    }
}

fn invalid(message: &str) -> Response {
    Response::Error {
        code: ErrorCode::Invalid,
        message: message.to_owned(),
    }
}

fn send(writer: &mut UnixStream, response: &Response) -> io::Result<()> {
    let mut line = serde_json::to_vec(response).map_err(io::Error::other)?;
    line.push(b'\n');
    writer.write_all(&line)
}
