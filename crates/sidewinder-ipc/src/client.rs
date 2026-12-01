// SPDX-License-Identifier: GPL-2.0-or-later
//! A blocking client for the daemon's socket.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use crate::protocol::{MAX_LINE, Request, Response};

/// Send one request and wait for its response.
///
/// `timeout` bounds the connect, the write and the wait for the answer. An
/// apply can take a few seconds (the keyboard is re-detected), so pick a
/// generous value for applies.
///
/// # Errors
/// The daemon is not running or not answering, or sent something that is not a
/// response.
pub fn request(socket: &Path, request: &Request, timeout: Duration) -> io::Result<Response> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let mut line = serde_json::to_vec(request).map_err(io::Error::other)?;
    line.push(b'\n');
    stream.write_all(&line)?;
    let mut reader = BufReader::new(stream.take(MAX_LINE as u64));
    let mut answer = String::new();
    reader.read_line(&mut answer)?;
    if answer.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "the daemon closed the connection without answering",
        ));
    }
    serde_json::from_str(&answer).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}
