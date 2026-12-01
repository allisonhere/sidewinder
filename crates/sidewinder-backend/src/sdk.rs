// SPDX-License-Identifier: GPL-2.0-or-later
//! A minimal client for OpenRGB's SDK network protocol.
//!
//! It never negotiates a protocol version (`REQUEST_PROTOCOL_VERSION`), so the
//! server keeps this client at protocol 0: device ids in requests are plain
//! controller indices and a controller count is a bare `u32`.

use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use sidewinder_core::Rgb;

use crate::BackendError;

const MAGIC: &[u8; 4] = b"ORGB";
const HEADER_LEN: usize = 16;
/// Largest reply payload accepted. Real controller data is a few kilobytes.
const MAX_PAYLOAD: usize = 1 << 20;
/// Packets of other kinds (such as device-list-changed notices) to skip while
/// waiting for a reply.
const MAX_SKIPPED: usize = 8;
const CLIENT_NAME: &[u8] = b"sidewinder\0";

const REQUEST_CONTROLLER_COUNT: u32 = 0;
const REQUEST_CONTROLLER_DATA: u32 = 1;
const SET_CLIENT_NAME: u32 = 50;
const RGBCONTROLLER_UPDATELEDS: u32 = 1050;

/// A controller the server listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Controller {
    /// Index to address it with.
    pub index: u32,
    /// Name the server reports.
    pub name: String,
    /// Number of LEDs, unnamed gap cells included.
    pub led_count: usize,
}

/// A connection to the SDK server, opened lazily and reopened after any error.
pub(crate) struct SdkClient {
    host: String,
    port: u16,
    io_timeout: Duration,
    stream: Option<TcpStream>,
    /// The controller found by the last successful lookup.
    target: Option<Controller>,
}

impl SdkClient {
    pub(crate) fn new(host: String, port: u16, io_timeout: Duration) -> Self {
        Self {
            host,
            port,
            io_timeout,
            stream: None,
            target: None,
        }
    }

    /// Enumerate the controllers and return the first whose name contains
    /// `needle`, ignoring case. Always asks the server, then caches the match.
    pub(crate) fn find(&mut self, needle: &str) -> Result<Controller, BackendError> {
        self.guarded(|client| client.lookup(needle))
    }

    /// Connect (if needed) and ask the server how many controllers it lists.
    /// Used to tell a usable server from a port that merely accepts.
    pub(crate) fn connected_controller_count(&mut self) -> Result<u32, BackendError> {
        self.guarded(Self::controller_count)
    }

    /// Send one colour per LED to the controller whose name contains `needle`.
    /// Refuses, sending nothing, when `cells` is not exactly one colour per LED
    /// the controller has: the server's array includes unnamed gap cells, and a
    /// shorter list would shift every LED after the first gap.
    pub(crate) fn update_leds(&mut self, needle: &str, cells: &[Rgb]) -> Result<(), BackendError> {
        self.guarded(|client| {
            let target = match client.target.clone() {
                Some(target) => target,
                None => client.lookup(needle)?,
            };
            if cells.len() != target.led_count {
                return Err(BackendError::Protocol(format!(
                    "LED count mismatch: frame has {} cells but `{}` has {} LEDs",
                    cells.len(),
                    target.name,
                    target.led_count
                )));
            }
            let packet = update_leds_packet(target.index, cells)?;
            client.write(&packet)
        })
    }

    /// Run `op` on a live connection. A failure of the connection or protocol
    /// drops the connection and the cached controller so the next call starts
    /// over; a controller that is simply not there only drops the cache.
    fn guarded<T>(
        &mut self,
        op: impl FnOnce(&mut Self) -> Result<T, BackendError>,
    ) -> Result<T, BackendError> {
        let result = self.ensure_connected().and_then(|()| op(self));
        match &result {
            Ok(_) => {}
            Err(BackendError::NotFound(_)) => self.target = None,
            Err(_) => {
                self.stream = None;
                self.target = None;
            }
        }
        result
    }

    fn lookup(&mut self, needle: &str) -> Result<Controller, BackendError> {
        self.target = None;
        let needle = needle.to_lowercase();
        let count = self.controller_count()?;
        for index in 0..count {
            let controller = self.controller(index)?;
            if controller.name.to_lowercase().contains(&needle) {
                self.target = Some(controller.clone());
                return Ok(controller);
            }
        }
        Err(BackendError::NotFound(if count == 0 {
            "the OpenRGB server lists no devices".to_owned()
        } else {
            format!("none of the {count} OpenRGB devices matches `{needle}`")
        }))
    }

    fn controller_count(&mut self) -> Result<u32, BackendError> {
        let payload = self.request(0, REQUEST_CONTROLLER_COUNT)?;
        Reader::new(&payload).u32()
    }

    fn controller(&mut self, index: u32) -> Result<Controller, BackendError> {
        let payload = self.request(index, REQUEST_CONTROLLER_DATA)?;
        parse_controller(index, &payload)
    }

    /// Connect if there is no connection or the old one is no longer usable.
    fn ensure_connected(&mut self) -> Result<(), BackendError> {
        if self.stream.as_ref().is_some_and(is_quiet_and_open) {
            return Ok(());
        }
        self.stream = None;
        self.target = None;
        let address = format!("{}:{}", self.host, self.port);
        let timeout = self.io_timeout;
        let addresses = address
            .to_socket_addrs()
            .map_err(|e| BackendError::Io(format!("cannot resolve {address}: {e}")))?;
        let mut last = None;
        let stream = addresses
            .into_iter()
            .find_map(|addr| match TcpStream::connect_timeout(&addr, timeout) {
                Ok(stream) => Some(stream),
                Err(e) => {
                    last = Some(e);
                    None
                }
            })
            .ok_or_else(|| match last {
                Some(e) => io_error(
                    &format!("cannot connect to the OpenRGB SDK at {address}"),
                    &e,
                ),
                None => BackendError::Io(format!("{address} resolves to no address")),
            })?;
        let setup = |stream: &TcpStream| -> io::Result<()> {
            stream.set_read_timeout(Some(timeout))?;
            stream.set_write_timeout(Some(timeout))?;
            stream.set_nodelay(true)
        };
        setup(&stream).map_err(|e| io_error("cannot configure the SDK connection", &e))?;
        self.stream = Some(stream);
        self.write(&packet(0, SET_CLIENT_NAME, CLIENT_NAME))
    }

    fn stream(&mut self) -> Result<&mut TcpStream, BackendError> {
        self.stream
            .as_mut()
            .ok_or_else(|| BackendError::Io("not connected to the OpenRGB SDK".into()))
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), BackendError> {
        let stream = self.stream()?;
        stream
            .write_all(bytes)
            .and_then(|()| stream.flush())
            .map_err(|e| io_error("cannot write to the OpenRGB SDK", &e))
    }

    /// Send an empty request and return the payload of its reply.
    fn request(&mut self, device_index: u32, opcode: u32) -> Result<Vec<u8>, BackendError> {
        self.write(&packet(device_index, opcode, &[]))?;
        for _ in 0..=MAX_SKIPPED {
            let (reply_opcode, payload) = self.read_packet()?;
            if reply_opcode == opcode {
                return Ok(payload);
            }
        }
        Err(BackendError::Protocol(format!(
            "no reply to request {opcode} among {} packets",
            MAX_SKIPPED + 1
        )))
    }

    fn read_packet(&mut self) -> Result<(u32, Vec<u8>), BackendError> {
        let stream = self.stream()?;
        let mut header = [0u8; HEADER_LEN];
        read_exact(stream, &mut header)?;
        if &header[..4] != MAGIC {
            return Err(BackendError::Protocol(
                "reply does not start with the ORGB magic".into(),
            ));
        }
        let word = |at: usize| {
            u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
        };
        let (opcode, size) = (word(8), word(12) as usize);
        if size > MAX_PAYLOAD {
            return Err(BackendError::Protocol(format!(
                "reply payload of {size} bytes is implausibly large"
            )));
        }
        let mut payload = vec![0u8; size];
        read_exact(stream, &mut payload)?;
        Ok((opcode, payload))
    }
}

/// True when the peer has neither closed the connection nor sent anything
/// unasked. A connection that fails this check is replaced rather than reused,
/// so a frame is not written into a socket the server already dropped.
fn is_quiet_and_open(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return false;
    }
    let mut probe = [0u8; 1];
    let quiet = matches!(
        stream.peek(&mut probe),
        Err(ref e) if e.kind() == io::ErrorKind::WouldBlock
    );
    quiet && stream.set_nonblocking(false).is_ok()
}

fn read_exact(stream: &mut TcpStream, buffer: &mut [u8]) -> Result<(), BackendError> {
    stream
        .read_exact(buffer)
        .map_err(|e| io_error("cannot read from the OpenRGB SDK", &e))
}

fn io_error(what: &str, error: &io::Error) -> BackendError {
    match error.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => {
            BackendError::Timeout(format!("{what}: no answer in time"))
        }
        io::ErrorKind::UnexpectedEof => {
            BackendError::Io(format!("{what}: the server closed the connection"))
        }
        _ => BackendError::Io(format!("{what}: {error}")),
    }
}

/// A packet: header (`ORGB`, device index, opcode, payload size, all little
/// endian) followed by the payload.
fn packet(device_index: u32, opcode: u32, payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER_LEN + payload.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&device_index.to_le_bytes());
    bytes.extend_from_slice(&opcode.to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

/// `RGBCONTROLLER_UPDATELEDS`: the payload is its own length as `u32`
/// (self-inclusive), the colour count as `u16`, then `r, g, b, 0` per colour.
fn update_leds_packet(device_index: u32, cells: &[Rgb]) -> Result<Vec<u8>, BackendError> {
    let count = u16::try_from(cells.len()).map_err(|_| {
        BackendError::Protocol(format!("{} colours do not fit one update", cells.len()))
    })?;
    let total = 4 + 2 + 4 * cells.len();
    let mut payload = Vec::with_capacity(total);
    payload.extend_from_slice(&(total as u32).to_le_bytes());
    payload.extend_from_slice(&count.to_le_bytes());
    for cell in cells {
        payload.extend_from_slice(&[cell.r, cell.g, cell.b, 0]);
    }
    Ok(packet(device_index, RGBCONTROLLER_UPDATELEDS, &payload))
}

/// Bounds-checked little-endian reads over a reply payload.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], BackendError> {
        let end = self
            .at
            .checked_add(len)
            .filter(|&end| end <= self.bytes.len())
            .ok_or_else(|| {
                BackendError::Protocol(format!(
                    "reply is {} bytes but needs {len} more at {}",
                    self.bytes.len(),
                    self.at
                ))
            })?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn u16(&mut self) -> Result<u16, BackendError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, BackendError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// A string: `u16` length including the trailing NUL, then the bytes.
    fn string(&mut self) -> Result<String, BackendError> {
        let len = usize::from(self.u16()?);
        let bytes = self.take(len)?;
        let text = bytes.strip_suffix(&[0]).unwrap_or(bytes);
        Ok(String::from_utf8_lossy(text).into_owned())
    }

    fn skip(&mut self, len: usize) -> Result<(), BackendError> {
        self.take(len).map(|_| ())
    }

    fn skip_u32s(&mut self, count: usize) -> Result<(), BackendError> {
        self.skip(count * 4)
    }
}

/// Parse a `REQUEST_CONTROLLER_DATA` reply at protocol 0. Only the name and the
/// LED count matter; the rest is skipped by its declared sizes.
fn parse_controller(index: u32, payload: &[u8]) -> Result<Controller, BackendError> {
    let mut r = Reader::new(payload);
    r.skip_u32s(2)?; // self-inclusive size, device type
    let name = r.string()?;
    for _ in 0..4 {
        r.string()?; // description, version, serial, location
    }
    let modes = r.u16()?;
    r.skip_u32s(1)?; // active mode
    for _ in 0..modes {
        r.string()?; // mode name
        r.skip_u32s(9)?; // value, flags, speed min/max, colours min/max, speed, direction, colour mode
        let colours = usize::from(r.u16()?);
        r.skip_u32s(colours)?;
    }
    let zones = r.u16()?;
    for _ in 0..zones {
        r.string()?; // zone name
        r.skip_u32s(4)?; // type, LEDs min/max/count
        let matrix_map = usize::from(r.u16()?);
        r.skip(matrix_map)?;
    }
    let led_count = usize::from(r.u16()?);
    for _ in 0..led_count {
        r.string()?; // LED name; empty for a gap cell
        r.skip_u32s(1)?; // LED value
    }
    Ok(Controller {
        index,
        name,
        led_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_is_magic_index_opcode_size_then_payload() {
        assert_eq!(
            packet(3, 1050, &[9, 8]),
            [
                b'O', b'R', b'G', b'B', 3, 0, 0, 0, 0x1a, 0x04, 0, 0, 2, 0, 0, 0, 9, 8
            ]
        );
    }

    #[test]
    fn update_leds_payload_is_size_count_then_rgb0_quads() {
        let bytes =
            update_leds_packet(1, &[Rgb::new(1, 2, 3), Rgb::BLACK, Rgb::new(255, 0, 7)]).unwrap();
        let (header, payload) = bytes.split_at(HEADER_LEN);
        assert_eq!(&header[..4], b"ORGB");
        assert_eq!(header[12..16], 18u32.to_le_bytes());
        assert_eq!(
            payload,
            [18, 0, 0, 0, 3, 0, 1, 2, 3, 0, 0, 0, 0, 0, 255, 0, 7, 0]
        );
    }

    #[test]
    fn a_truncated_controller_reply_is_a_protocol_error_not_a_panic() {
        assert!(matches!(
            parse_controller(0, &[0, 0, 0, 0, 1, 0, 0, 0, 9, 0, b'a']),
            Err(BackendError::Protocol(_))
        ));
    }
}
