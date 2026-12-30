//! Kitty remote control: finds and trusts the socket, and makes framed calls under one
//! deadline.
//!
//! A call runs under one `Instant` deadline shared by the write and every read, so a peer
//! that dribbles a byte at a time still fails when the deadline passes. `UnixStream::connect`
//! has no timeout in std (a unix connect to a listening socket returns at once, but a peer
//! with a full backlog can stall it), so every call belongs on the worker thread, never on
//! the frame path.
//!
//! A call about one window names it by its id, and the id is never left out: kitty takes a
//! missing match to mean whichever window is in front.
//!
//! Must not know: the app's types.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ccworld_json::{Value, parse, write::quote};

use crate::graphics::base64;
use crate::ls::{OsWindow, parse_ls};

#[cfg(test)]
mod socket_tests;
#[cfg(test)]
pub(crate) mod tests;

/// The largest reply frame accepted, in bytes; `ls` with many windows stays far below it.
pub const MAX_REPLY: usize = 16 * 1024 * 1024;

/// The largest reply to `get-text` accepted: a 1,000 x 500 screen with a colour on every
/// cell is under it.
pub(crate) const MAX_SCREEN_REPLY: usize = 4 << 20;

/// Opens a remote-control frame (DCS `@kitty-cmd`).
const START: &[u8] = b"\x1bP@kitty-cmd";
/// Closes a frame (ST).
const END: &[u8] = b"\x1b\\";
/// The protocol version sent with every command, as kitty's own `kitten @` sends it.
const VERSION: &str = "[0,14,2]";
/// Said when no step of the lookup finds a usable socket.
pub(crate) const NOT_FOUND: &str = "kitty remote control socket not found";
/// Said when the deadline passes before the reply is complete.
const TOO_SLOW: &str = "no reply from kitty in time";

/// An environment entry under which no socket is found and none is looked for, for a caller
/// that must not reach the terminal by remote control.
pub const NO_REMOTE: (&str, &str) = ("CCWORLD_KITTY_SOCKET", "");

/// Finds kitty's remote-control socket. In order: `CCWORLD_KITTY_SOCKET`; `KITTY_LISTEN_ON`
/// when it is `unix:<path>` (any other form is an error); `<TMPDIR>/kitty-<KITTY_PID>`; then
/// the one `kitty-<pid>` entry of `TMPDIR` for which `kitty_alive` is true (several such
/// entries are an error: which kitty is meant cannot be told).
/// `TMPDIR` comes from `env` alone, `/tmp` when absent. Every answer has passed
/// `trusted_socket`.
pub fn find_socket(
    env: &BTreeMap<String, String>,
    own_uid: u32,
    kitty_alive: &dyn Fn(u32) -> bool,
) -> Result<PathBuf, String> {
    if let Some(path) = env.get("CCWORLD_KITTY_SOCKET") {
        return checked(PathBuf::from(path), own_uid);
    }
    if let Some(addr) = env.get("KITTY_LISTEN_ON") {
        return match addr.strip_prefix("unix:") {
            Some(path) if !path.starts_with('@') => checked(PathBuf::from(path), own_uid),
            _ => Err(format!("kitty listens on {addr}, which ccworld cannot use")),
        };
    }
    let tmp = Path::new(env.get("TMPDIR").map_or("/tmp", String::as_str));
    if let Some(pid) = env.get("KITTY_PID").and_then(|p| p.parse::<u32>().ok()) {
        let path = tmp.join(format!("kitty-{pid}"));
        if trusted_socket(&path, own_uid) {
            return Ok(path);
        }
    }
    let entries = fs::read_dir(tmp).map_err(|_| NOT_FOUND.to_string())?;
    let live = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let pid = e
                .file_name()
                .to_str()?
                .strip_prefix("kitty-")?
                .parse()
                .ok()?;
            let path = e.path();
            (trusted_socket(&path, own_uid) && kitty_alive(pid)).then_some(path)
        })
        .collect::<Vec<_>>();
    match <[PathBuf; 1]>::try_from(live) {
        Ok([path]) => Ok(path),
        Err(live) if live.is_empty() => Err(NOT_FOUND.to_string()),
        Err(_) => Err("several kitty instances are listening; set CCWORLD_KITTY_SOCKET".into()),
    }
}

/// `path` itself if it passes `trusted_socket`, else an error naming it.
fn checked(path: PathBuf, own_uid: u32) -> Result<PathBuf, String> {
    if trusted_socket(&path, own_uid) {
        Ok(path)
    } else {
        Err(untrusted(&path))
    }
}

/// The error for a socket that fails `trusted_socket`.
fn untrusted(path: &Path) -> String {
    format!("{} is not a kitty socket of this user", path.display())
}

/// True if `path` itself (a symlink is not followed) is a unix socket owned by `own_uid`, in
/// a directory that passes `trusted_dir`, so that no other user can stand in for kitty at the
/// moment of the check. `Remote::call` repeats it before every connect; a swap between that
/// check and the connect itself is not prevented.
pub fn trusted_socket(path: &Path, own_uid: u32) -> bool {
    let socket =
        fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket() && m.uid() == own_uid);
    socket && path.parent().is_some_and(|dir| trusted_dir(dir, own_uid))
}

/// True if `dir` belongs to `own_uid` or root and no one else can write to it, or only with
/// the sticky bit set, which bars them from renaming or removing what is ours.
fn trusted_dir(dir: &Path, own_uid: u32) -> bool {
    fs::metadata(dir).is_ok_and(|m| {
        let others_write = m.mode() & 0o022 != 0;
        let sticky = m.mode() & 0o1000 != 0;
        (m.uid() == own_uid || m.uid() == 0) && (!others_write || sticky)
    })
}

/// The frame that sends `cmd` with `payload`, as `kitten @` writes it.
pub fn encode_command(cmd: &str, payload: &Value) -> Vec<u8> {
    let body = format!(
        r#"{{"cmd":{},"version":{VERSION},"payload":{}}}"#,
        quote(cmd),
        payload.to_compact()
    );
    [START, body.as_bytes(), END].concat()
}

/// Reads one whole reply frame: `Some(data)` when kitty said ok and sent data (still raw: for
/// `ls` a JSON string), `None` when it said ok without data, and an error when it refused,
/// when the frame is malformed or larger than `MAX_REPLY`.
pub fn decode_reply(frame: &[u8]) -> Result<Option<Value>, String> {
    if frame.len() > MAX_REPLY {
        return Err("kitty's reply is too large".to_string());
    }
    let body = frame
        .strip_prefix(START)
        .and_then(|b| b.strip_suffix(END))
        .ok_or("kitty's reply is not a remote control frame")?;
    let text = std::str::from_utf8(body).map_err(|_| "kitty's reply is not UTF-8")?;
    let mut reply = parse(text).map_err(|e| format!("kitty's reply is not JSON: {e}"))?;
    match reply.get("ok").and_then(Value::as_bool) {
        Some(true) => Ok(reply.remove("data").filter(|d| *d != Value::Null)),
        Some(false) => {
            let why = reply.get("error").and_then(Value::as_str);
            Err(format!(
                "kitty refused: {}",
                why.unwrap_or("no reason given")
            ))
        }
        None => Err("kitty's reply does not say whether it worked".to_string()),
    }
}

/// A program to start in a new tab.
#[derive(Clone, Copy, Debug)]
pub struct NewTab<'a> {
    /// The program, by absolute path, and its arguments.
    pub args: &'a [String],
    /// The directory it starts in.
    pub cwd: &'a str,
    /// The window's user variable, as `NAME=VALUE`.
    pub var: &'a str,
    /// Environment variables, each `NAME=VALUE`, laid over kitty's own.
    pub env: &'a [String],
}

impl NewTab<'_> {
    /// The payload of kitty's `launch` that opens this tab.
    fn payload(&self) -> Value {
        let list = |all: &[String]| Value::Array(all.iter().map(|s| s.as_str().into()).collect());
        Value::Object(vec![
            ("args".to_string(), list(self.args)),
            ("type".to_string(), "tab".into()),
            ("cwd".to_string(), self.cwd.into()),
            ("var".to_string(), Value::Array(vec![self.var.into()])),
            ("env".to_string(), list(self.env)),
        ])
    }
}

/// The most bytes of an encoded `launch`: kitty drops a remote-control message over 64 KiB,
/// and the rest is margin.
const MAX_LAUNCH: usize = 60 << 10;

/// Refuses a tab kitty would not open as asked. One has an argument starting with `@`, in
/// whose place `launch` puts something of its own, such as `@selection`; the other encodes to
/// more than [`MAX_LAUNCH`] bytes.
pub(crate) fn refuse_unsendable(tab: &NewTab) -> Result<(), String> {
    if let Some(arg) = tab.args.iter().find(|arg| arg.starts_with('@')) {
        return Err(format!(
            "kitty would replace the argument {arg}, which starts with @"
        ));
    }
    if encode_command("launch", &tab.payload()).len() > MAX_LAUNCH {
        let kib = MAX_LAUNCH >> 10;
        return Err(format!(
            "the launch is over the {kib} KiB kitty is sent in one command"
        ));
    }
    Ok(())
}

/// A connection point to kitty: each call checks the socket with `trusted_socket` (two `stat`
/// calls), opens it, sends one command and reads one reply.
#[derive(Clone, Debug)]
pub struct Remote {
    /// The socket.
    path: PathBuf,
    /// The user the socket and its directory must belong to.
    own_uid: u32,
}

impl Remote {
    /// A remote for the socket at `path`, which `own_uid` must own; nothing is opened until a
    /// call.
    pub fn new(path: PathBuf, own_uid: u32) -> Remote {
        Remote { path, own_uid }
    }

    /// The socket this remote calls.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Sends `cmd` with `payload` and waits for the reply, all within `deadline` (connecting
    /// excepted; see the module comment). The socket is checked with `trusted_socket` right
    /// before the connect, and a socket that no longer passes fails the call without
    /// connecting. The result is otherwise `decode_reply`'s.
    pub fn call(
        &self,
        cmd: &str,
        payload: &Value,
        deadline: Duration,
    ) -> Result<Option<Value>, String> {
        self.call_capped(cmd, payload, deadline, MAX_REPLY)
    }

    /// [`Remote::call`] that gives up on a reply of more than `cap` bytes.
    pub(crate) fn call_capped(
        &self,
        cmd: &str,
        payload: &Value,
        deadline: Duration,
        cap: usize,
    ) -> Result<Option<Value>, String> {
        let end = Instant::now()
            .checked_add(deadline)
            .ok_or("the deadline is too far away")?;
        // A socket that is gone (kitty quit) is unreachable, not untrusted.
        if let Err(e) = fs::symlink_metadata(&self.path)
            && e.kind() == io::ErrorKind::NotFound
        {
            return Err(format!("cannot reach kitty: {e}"));
        }
        if !trusted_socket(&self.path, self.own_uid) {
            return Err(untrusted(&self.path));
        }
        let mut stream =
            UnixStream::connect(&self.path).map_err(|e| format!("cannot reach kitty: {e}"))?;
        send(&mut stream, &encode_command(cmd, payload), end)?;
        decode_reply(&receive(&mut stream, end, cap)?)
    }

    /// Kitty's windows, from its `ls` command.
    pub fn ls(&self, deadline: Duration) -> Result<Vec<OsWindow>, String> {
        match self.call("ls", &Value::Object(Vec::new()), deadline)? {
            Some(data) => Ok(parse_ls(&data)),
            None => Err("kitty sent no window list".to_string()),
        }
    }

    /// Gives focus to the window with kitty id `id`, raising its tab and OS window.
    pub fn focus_window(&self, id: u64, deadline: Duration) -> Result<(), String> {
        let payload = Value::Object(vec![("match".to_string(), format!("id:{id}").into())]);
        self.call("focus-window", &payload, deadline).map(|_| ())
    }

    /// Closes the window with kitty id `id`; one that is already gone is not an error.
    pub fn close_window(&self, id: u64, deadline: Duration) -> Result<(), String> {
        let payload = Value::Object(vec![
            ("match".to_string(), format!("id:{id}").into()),
            ("ignore_no_match".to_string(), true.into()),
        ]);
        self.call("close-window", &payload, deadline).map(|_| ())
    }

    /// Opens `tab` as a new tab, which takes the focus. This is what `kitten @ launch
    /// --type=tab --var` sends. An argument starting with `@`, or a command over 60 KiB once
    /// encoded, is an error and nothing is sent.
    pub fn launch_tab(&self, tab: &NewTab, deadline: Duration) -> Result<(), String> {
        refuse_unsendable(tab)?;
        self.call("launch", &tab.payload(), deadline).map(|_| ())
    }

    /// The window `id` as kitty lists it; an error once it is gone.
    pub(crate) fn ls_window(&self, id: u64, deadline: Duration) -> Result<Vec<OsWindow>, String> {
        match self.call("ls", &about(id, Vec::new()), deadline)? {
            Some(data) => Ok(parse_ls(&data)),
            None => Err("kitty sent no window list".to_string()),
        }
    }

    /// What window `id` shows, with its colours, its cursor and a return at the end of every
    /// row.
    pub(crate) fn screen_text(&self, id: u64, deadline: Duration) -> Result<String, String> {
        let payload = about(
            id,
            vec![
                ("extent", "screen".into()),
                ("ansi", true.into()),
                ("cursor", true.into()),
                ("wrap_markers", true.into()),
            ],
        );
        let data = self.call_capped("get-text", &payload, deadline, MAX_SCREEN_REPLY)?;
        match data {
            Some(Value::String(text)) => Ok(text),
            _ => Err("kitty sent no text".to_string()),
        }
    }

    /// Types `text` into window `id`; as one paste when `paste`, bracketed if the program
    /// there has asked for that.
    pub(crate) fn send_text(
        &self,
        id: u64,
        text: &str,
        paste: bool,
        deadline: Duration,
    ) -> Result<(), String> {
        let bracketed = if paste { "auto" } else { "disable" };
        let payload = about(
            id,
            vec![
                ("data", format!("base64:{}", base64(text.as_bytes())).into()),
                ("bracketed_paste", bracketed.into()),
            ],
        );
        self.call("send-text", &payload, deadline).map(|_| ())
    }

    /// Presses `key`, named as in `kitty.conf`, in window `id`; kitty encodes it as the
    /// program there has asked keys to be.
    pub(crate) fn send_key(&self, id: u64, key: &str, deadline: Duration) -> Result<(), String> {
        self.send_keys(id, &[key], deadline)
    }

    /// [`Remote::send_key`] for each of `keys` in turn, in one call.
    pub(crate) fn send_keys(
        &self,
        id: u64,
        keys: &[&str],
        deadline: Duration,
    ) -> Result<(), String> {
        let keys = keys.iter().map(|&key| key.into()).collect();
        let payload = about(id, vec![("keys", Value::Array(keys))]);
        self.call("send-key", &payload, deadline).map(|_| ())
    }
}

/// A payload that names the window `id`, and `rest`.
fn about(id: u64, rest: Vec<(&str, Value)>) -> Value {
    let matching = ("match", format!("id:{id}").into());
    let members = std::iter::once(matching).chain(rest);
    Value::Object(members.map(|(k, v)| (k.to_string(), v)).collect())
}

/// The time left before `end`, or the timeout error once none is.
fn left(end: Instant) -> Result<Duration, String> {
    let d = end.saturating_duration_since(Instant::now());
    if d.is_zero() {
        Err(TOO_SLOW.to_string())
    } else {
        Ok(d)
    }
}

/// Limits the next read or write on `stream` to the time left before `end`.
fn limit(stream: &UnixStream, end: Instant) -> Result<(), String> {
    let d = Some(left(end)?);
    tolerate_shut(stream.set_read_timeout(d))?;
    tolerate_shut(stream.set_write_timeout(d))
}

/// The result of setting a socket option, with `InvalidInput` (EINVAL) passed over.
///
/// macOS refuses socket options with EINVAL once the peer has shut both directions, as a
/// peer may right after replying. Neither a read nor a write can block on such a socket, so
/// the read still collects the reply already buffered. Any other refusal is an error.
fn tolerate_shut(r: io::Result<()>) -> Result<(), String> {
    match r {
        Err(e) if e.kind() == io::ErrorKind::InvalidInput => Ok(()),
        r => r.map_err(|e| io_error(&e)),
    }
}

/// An I/O failure in words; a timed-out read or write is the deadline passing.
fn io_error(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => TOO_SLOW.to_string(),
        _ => format!("lost the connection to kitty: {e}"),
    }
}

/// Writes all of `bytes`, each write limited to the time left before `end`.
fn send(stream: &mut UnixStream, mut bytes: &[u8], end: Instant) -> Result<(), String> {
    while !bytes.is_empty() {
        limit(stream, end)?;
        match stream.write(bytes) {
            Ok(0) => return Err("kitty closed the connection".to_string()),
            Ok(n) => bytes = bytes.get(n..).unwrap_or_default(),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(io_error(&e)),
        }
    }
    Ok(())
}

/// Reads up to and including the first frame terminator, each read limited to the time left
/// before `end`. Gives up once `cap` bytes arrive without one.
fn receive(stream: &mut UnixStream, end: Instant, cap: usize) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        limit(stream, end)?;
        let n = match stream.read(&mut chunk) {
            Ok(0) => return Err("kitty closed the connection without replying".to_string()),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(io_error(&e)),
        };
        // The terminator may straddle two reads; searching only the new bytes (and the one
        // before) keeps a 16 MiB reply linear rather than quadratic.
        let from = buf.len().saturating_sub(1);
        buf.extend_from_slice(chunk.get(..n).unwrap_or_default());
        if let Some(at) = buf
            .get(from..)
            .and_then(|b| b.windows(2).position(|w| w == END))
        {
            buf.truncate(from + at + END.len());
            return Ok(buf);
        }
        if buf.len() >= cap {
            return Err("kitty's reply is too large".to_string());
        }
    }
}
