//! The collector's HTTP side: one connection at a time, one request on it, answered and
//! closed. Only `POST /v1/logs` is served; the body goes to `otlp` and its events to the
//! `Store`.
//!
//! The connection is closed after every answer (`Connection: close`) because a client that
//! kept it open would hold the only connection the collector serves and starve every other
//! session's exporter.
//!
//! Must not know: what the events mean, or where the file is.

use super::otlp::{Malformed, records};
use super::store::Store;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpListener;
use std::thread::sleep;
use std::time::Duration;

/// `200 OK`.
const OK: &str = "200 OK";
/// A request that cannot be understood, or a body that is not an OTLP JSON export.
const BAD_REQUEST: &str = "400 Bad Request";
/// Anything but `POST /v1/logs`.
const NOT_FOUND: &str = "404 Not Found";
/// A body with neither a length nor chunks.
const LENGTH_REQUIRED: &str = "411 Length Required";
/// A body over the limit.
const TOO_LARGE: &str = "413 Payload Too Large";
/// A body in a content coding the collector cannot undo.
const UNSUPPORTED: &str = "415 Unsupported Media Type";
/// The file could not be written.
const FAILED: &str = "500 Internal Server Error";

/// The longest chunk-size line or chunk terminator read: a size in hex and a few extensions.
const MAX_LINE: usize = 256;

/// How much a connection may take: what is read of a request, and how long it may sit idle.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The most bytes of body read; a request that declares more gets 413.
    pub body: usize,
    /// The most bytes of request line and headers read.
    pub head: usize,
    /// How long a read or a write may wait before the connection is closed.
    pub idle: Duration,
}

impl Limits {
    /// 1 MiB of body, 16 KiB of headers, 5 seconds idle.
    pub const STANDARD: Limits = Limits {
        body: 1 << 20,
        head: 16 << 10,
        idle: Duration::from_secs(5),
    };
}

/// Accepts and answers `connections` connections, one at a time, then returns; a collector
/// that runs until it is stopped passes `usize::MAX`. A connection that cannot be set up is
/// dropped.
pub fn serve(listener: &TcpListener, store: &mut Store, limits: &Limits, connections: usize) {
    for stream in listener.incoming().take(connections) {
        let Ok(mut stream) = stream else {
            // A failure that repeats (no file handles left) must not spin the CPU.
            sleep(Duration::from_millis(50));
            continue;
        };
        let timed = stream
            .set_read_timeout(Some(limits.idle))
            .and_then(|()| stream.set_write_timeout(Some(limits.idle)));
        if timed.is_ok() {
            handle(&mut stream, limits, store);
        }
    }
}

/// Reads one request from `stream`, answers it and returns. A stream that fails or goes idle
/// gets no answer.
pub fn handle<S: Read + Write>(stream: &mut S, limits: &Limits, store: &mut Store) {
    let status = match receive(stream, limits) {
        Ok(body) => match records(&body) {
            Ok(events) => store.append(events).map_or(FAILED, |_| OK),
            Err(Malformed) => BAD_REQUEST,
        },
        Err(Stop::Gone) => return,
        Err(Stop::Reply(status)) => status,
    };
    let answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
    );
    // A client that has gone has nobody to tell.
    stream
        .write_all(answer.as_bytes())
        .and_then(|()| stream.flush())
        .ok();
}

/// Why a request ended without a body to keep.
#[derive(Clone, Copy)]
enum Stop {
    /// The connection ended, failed or went idle: nobody to answer.
    Gone,
    /// Answer with this status and close.
    Reply(&'static str),
}

/// What the request line and headers say that matters.
struct Head {
    method: String,
    path: String,
    length: Option<usize>,
    chunked: bool,
    /// A content coding other than none.
    encoded: bool,
}

/// The body of a `POST /v1/logs`, or the reason there is none.
fn receive<R: Read>(stream: &mut R, limits: &Limits) -> Result<Vec<u8>, Stop> {
    let mut input = Input {
        stream,
        buf: Vec::new(),
        pos: 0,
    };
    let head = Head::parse(&input.head(limits.head)?)?;
    if head.method != "POST" || head.path != "/v1/logs" {
        return Err(Stop::Reply(NOT_FOUND));
    }
    if head.encoded {
        return Err(Stop::Reply(UNSUPPORTED));
    }
    if head.chunked {
        return input.chunked(limits.body);
    }
    match head.length {
        None => Err(Stop::Reply(LENGTH_REQUIRED)),
        Some(length) if length > limits.body => Err(Stop::Reply(TOO_LARGE)),
        Some(length) => input.take(length),
    }
}

impl Head {
    /// Reads the request line and the headers; names are matched whatever their case.
    fn parse(raw: &[u8]) -> Result<Head, Stop> {
        let bad = Stop::Reply(BAD_REQUEST);
        let text = std::str::from_utf8(raw).map_err(|_| bad)?;
        let mut lines = text.split("\r\n");
        let mut start = lines.next().unwrap_or_default().split(' ');
        let (Some(method), Some(target), Some(version)) =
            (start.next(), start.next(), start.next())
        else {
            return Err(bad);
        };
        if !version.starts_with("HTTP/1.") {
            return Err(bad);
        }
        let mut head = Head {
            method: method.to_string(),
            path: target
                .split_once('?')
                .map_or(target, |(path, _)| path)
                .to_string(),
            length: None,
            chunked: false,
            encoded: false,
        };
        for line in lines {
            let Some((name, value)) = line.split_once(':') else {
                return Err(bad);
            };
            let value = value.trim();
            match name.to_ascii_lowercase().as_str() {
                "content-length" => head.length = Some(value.parse().map_err(|_| bad)?),
                "transfer-encoding" => head.chunked = value.eq_ignore_ascii_case("chunked"),
                "content-encoding" => head.encoded = !value.eq_ignore_ascii_case("identity"),
                _ => {}
            }
        }
        Ok(head)
    }
}

/// A stream read in pieces, with what was read and not yet used.
struct Input<'a, R> {
    stream: &'a mut R,
    buf: Vec<u8>,
    /// Where the unused bytes of `buf` begin.
    pos: usize,
}

impl<R: Read> Input<'_, R> {
    /// Reads more bytes into `buf`; the end of the stream and a failed or idle read are `Gone`.
    fn fill(&mut self) -> Result<(), Stop> {
        let mut chunk = [0u8; 8192];
        loop {
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(Stop::Gone),
                Ok(n) => {
                    self.buf.extend_from_slice(&chunk[..n]);
                    return Ok(());
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return Err(Stop::Gone),
            }
        }
    }

    /// The bytes before the blank line that ends the headers, at most `max` of them.
    fn head(&mut self, max: usize) -> Result<Vec<u8>, Stop> {
        loop {
            if let Some(end) = find(&self.buf[self.pos..], b"\r\n\r\n") {
                let head = self.buf[self.pos..self.pos + end].to_vec();
                self.pos += end + 4;
                return if head.len() > max {
                    Err(Stop::Reply(BAD_REQUEST))
                } else {
                    Ok(head)
                };
            }
            // Nothing has been used yet, so `pos` is 0 here.
            if self.buf.len() > max {
                return Err(Stop::Reply(BAD_REQUEST));
            }
            self.fill()?;
        }
    }

    /// The next `n` bytes.
    fn take(&mut self, n: usize) -> Result<Vec<u8>, Stop> {
        while self.buf.len() - self.pos < n {
            self.fill()?;
        }
        let taken = self.buf[self.pos..self.pos + n].to_vec();
        self.pos += n;
        Ok(taken)
    }

    /// The bytes before the next CRLF, at most `MAX_LINE` of them.
    fn line(&mut self) -> Result<Vec<u8>, Stop> {
        loop {
            if let Some(end) = find(&self.buf[self.pos..], b"\r\n") {
                if end > MAX_LINE {
                    return Err(Stop::Reply(BAD_REQUEST));
                }
                let line = self.buf[self.pos..self.pos + end].to_vec();
                self.pos += end + 2;
                return Ok(line);
            }
            // The carriage return of a line's end may have come without its line feed.
            if self.buf.len() - self.pos > MAX_LINE + 1 {
                return Err(Stop::Reply(BAD_REQUEST));
            }
            self.fill()?;
        }
    }

    /// A chunked body of at most `limit` bytes. A chunk that would take it past `limit` is
    /// refused before its data is read.
    fn chunked(&mut self, limit: usize) -> Result<Vec<u8>, Stop> {
        let bad = Stop::Reply(BAD_REQUEST);
        let mut body = Vec::new();
        loop {
            let line = self.line()?;
            let text = std::str::from_utf8(&line).map_err(|_| bad)?;
            let size = text.split(';').next().unwrap_or_default().trim();
            let size = usize::from_str_radix(size, 16).map_err(|_| bad)?;
            if size == 0 {
                return Ok(body);
            }
            if size > limit - body.len() {
                return Err(Stop::Reply(TOO_LARGE));
            }
            body.extend(self.take(size)?);
            if !self.line()?.is_empty() {
                return Err(bad);
            }
        }
    }
}

/// Where `needle` first occurs in `haystack`.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests;
