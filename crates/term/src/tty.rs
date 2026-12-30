//! Raw mode through `stty` (from PATH, then /bin/stty), finding a program on PATH by absolute
//! path, `run_with_deadline`, the stdin thread, the bytes that enter and leave the full
//! screen, and the variables no child is to inherit.
//!
//! Must not know: kitty remote control.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

pub(crate) mod outbox;
#[cfg(test)]
mod tests;

/// How often `run_with_deadline` looks whether the child has exited.
const POLL: Duration = Duration::from_millis(5);

/// How long one `stty` call may take. It answers in a few milliseconds; a wedged terminal
/// must not hang start-up or, worse, the restore on the way out.
const STTY_DEADLINE: Duration = Duration::from_secs(2);

/// The fallback when no `stty` is on PATH. NixOS has no `/bin/stty`, which is why PATH
/// comes first.
const BIN_STTY: &str = "/bin/stty";

/// The most output `run_with_deadline` keeps: `stty -g` prints under 200 bytes, and a
/// runaway child cannot fill memory before its deadline.
const MAX_STDOUT: u64 = 1 << 20;

/// Alternate screen, hidden cursor, focus reports, bracketed paste (mode 2004, so pasted text
/// arrives between markers the decoder drops), in-band resize reports (mode 2048), then the
/// cursor home and the screen cleared.
pub const ENTER: &[u8] = b"\x1b[?1049h\x1b[?25l\x1b[?1004h\x1b[?2004h\x1b[?2048h\x1b[H\x1b[2J";

/// Has the terminal tell every key apart while what is typed goes to another window, and report
/// the mouse's buttons and wheel: pushes the disambiguate flag of kitty's keyboard protocol
/// (<https://sw.kovidgoyal.net/kitty/keyboard-protocol/>), then turns on button reports (1000)
/// in the SGR form (1006). A terminal without one of these ignores it.
pub const TYPING_ON: &[u8] = b"\x1b[>1u\x1b[?1006h\x1b[?1000h";

/// Undoes `TYPING_ON`.
pub const TYPING_OFF: &[u8] = b"\x1b[?1000l\x1b[?1006l\x1b[<u";

/// Ends any synchronized update a frame left open, undoes `TYPING_ON` while still on the screen
/// whose stack of keyboard flags it is on (with nothing turned on this does nothing), undoes `ENTER` in reverse order and resets
/// colours, so the shell gets back the screen it had.
pub const LEAVE: &[u8] =
    b"\x1b[?2026l\x1b[?1000l\x1b[?1006l\x1b[<u\x1b[?2048l\x1b[?2004l\x1b[?1004l\x1b[?25h\x1b[?1049l\x1b[0m";

/// Sets the kitty user variable `ccworld` to `1` on this window, so a key mapping can match it
/// with `var:ccworld` (docs/decisions/0091). Written after `ENTER` by the full-screen
/// terminal only: commands that print and exit never set it.
pub const MARK: &[u8] = b"\x1b]1337;SetUserVar=ccworld=MQ==\x07";

/// Removes the variable `MARK` set. Written after `LEAVE` on every path that gives the screen
/// back.
pub const UNMARK: &[u8] = b"\x1b]1337;SetUserVar=ccworld\x07";

/// Runs `program` with `args` and returns its standard output once it exits with status 0.
/// Its standard input is this process's own when `stdin_tty` is true (so `stty` acts on the
/// terminal), else empty; its standard error is discarded.
///
/// Fails with the spawn error, with `ErrorKind::Other` on a non-zero exit, with
/// `ErrorKind::InvalidData` for output over 1 MiB or not UTF-8, or with `ErrorKind::TimedOut`
/// once `deadline` has passed, which bounds the whole call. A child still running then is
/// killed and reaped before this returns; a grandchild holding the output pipe is not killed,
/// and the thread reading the pipe lives as long as it does.
pub fn run_with_deadline(
    program: &str,
    args: &[&str],
    stdin_tty: bool,
    deadline: Duration,
) -> io::Result<String> {
    let named = |e: io::Error| io::Error::new(e.kind(), format!("{program}: {e}"));
    let end = Instant::now()
        .checked_add(deadline)
        .ok_or(io::ErrorKind::InvalidInput)?;
    let mut child = spawn(program, args, stdin_tty)?;
    // Read on a thread of its own: a child that fills the pipe would otherwise block until
    // the deadline instead of exiting.
    let (tx, rx) = mpsc::channel();
    if let Some(out) = child.stdout.take() {
        thread::Builder::new()
            .name("ccworld-run".to_string())
            .spawn(move || {
                // The receiver is gone only once `run_with_deadline` has given up.
                tx.send(read_capped(out)).ok();
            })?;
    }
    let status = wait_until(&mut child, end).map_err(named)?;
    // A grandchild can keep the pipe open after the child exits, so the read shares the
    // deadline.
    let left = end.saturating_duration_since(Instant::now());
    let bytes = rx
        .recv_timeout(left)
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))
        .and_then(|read| read)
        .map_err(named)?;
    if !status.success() {
        return Err(io::Error::other(format!("{program} exited with {status}")));
    }
    String::from_utf8(bytes).map_err(|_| named(io::ErrorKind::InvalidData.into()))
}

/// Reads `out` to its end if that is at most `MAX_STDOUT` bytes; `InvalidData` if more.
fn read_capped(mut out: impl Read) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    // One byte past the cap tells exactly `MAX_STDOUT` from more.
    (&mut out).take(MAX_STDOUT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 <= MAX_STDOUT {
        return Ok(bytes);
    }
    // Draining lets the child exit instead of blocking on a full pipe.
    io::copy(&mut out, &mut io::sink())?;
    Err(io::ErrorKind::InvalidData.into())
}

/// What [`without_hidden`] takes out; nothing until [`hide_from_children`].
static HIDDEN: OnceLock<&[&str]> = OnceLock::new();

/// From now on, no child of a command passed through [`without_hidden`] gets the variables
/// `names`. Only the first call counts.
pub fn hide_from_children(names: &'static [&'static str]) {
    HIDDEN.get_or_init(|| names);
}

/// Takes the variables named to [`hide_from_children`] out of the environment `command` gives
/// its child, whether it inherits them or was handed them.
pub fn without_hidden(command: &mut Command) -> &mut Command {
    for name in HIDDEN.get().copied().unwrap_or_default() {
        command.env_remove(name);
    }
    command
}

fn spawn(program: &str, args: &[&str], stdin_tty: bool) -> io::Result<Child> {
    let stdin = if stdin_tty {
        Stdio::inherit()
    } else {
        Stdio::null()
    };
    without_hidden(
        Command::new(program)
            .args(args)
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
    )
    .spawn()
}

/// Waits for `child` to exit; at `end` kills it, reaps it and fails with `TimedOut`.
fn wait_until(child: &mut Child, end: Instant) -> io::Result<ExitStatus> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() >= end {
            child.kill().ok();
            child.wait()?;
            return Err(io::Error::new(io::ErrorKind::TimedOut, "deadline passed"));
        }
        thread::sleep(POLL);
    }
}

/// The first `<dir>/<name>` for which `exists` holds, `dir` taken in order from the absolute
/// entries of `path_var` (a PATH value); `None` when there is none. Empty and relative
/// entries are skipped: they would resolve against the current directory, where anyone who
/// can write there could plant the program (docs/decisions/0023).
pub fn find_program(
    name: &str,
    path_var: Option<&str>,
    exists: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    path_var?
        .split(':')
        .filter(|dir| dir.starts_with('/'))
        .map(|dir| Path::new(dir).join(name))
        .find(|p| exists(p))
}

/// Runs `stty` with the given arguments and returns its standard output. The real one acts
/// on the terminal; tests drive the functions below with a fake.
pub trait Runner: Send {
    /// Runs `stty args` and returns what it printed, or why it failed.
    fn run(&self, args: &[&str]) -> io::Result<String>;
}

/// The real `stty`, run with the process's own standard input so it acts on the terminal.
#[derive(Debug)]
pub struct SttyRunner {
    /// The `stty` program found by `locate`.
    program: PathBuf,
}

impl SttyRunner {
    /// Finds `stty`: [`find_program`] on `path_var` (the PATH value), else `/bin/stty`.
    /// `exists` says whether a file is there, so tests need no real files.
    /// Fails with `ErrorKind::NotFound` and words saying stty was not found.
    pub fn locate(
        path_var: Option<&str>,
        exists: &dyn Fn(&Path) -> bool,
    ) -> io::Result<SttyRunner> {
        let program = find_program("stty", path_var, exists)
            .or_else(|| Some(PathBuf::from(BIN_STTY)).filter(|p| exists(p)))
            .ok_or_else(|| {
                let words = "stty was not found on PATH or at /bin/stty; ccworld needs it to \
                             put the terminal in raw mode";
                io::Error::new(io::ErrorKind::NotFound, words)
            })?;
        Ok(SttyRunner { program })
    }
}

impl Runner for SttyRunner {
    fn run(&self, args: &[&str]) -> io::Result<String> {
        // Built from a `&str` in `locate`, so the conversion is lossless.
        run_with_deadline(&self.program.to_string_lossy(), args, true, STTY_DEADLINE)
    }
}

/// Saves the terminal's settings, then switches it to raw mode without echo. Returns the
/// saved settings (`stty -g`, trimmed) for `restore`. On failure the terminal is left as it
/// was.
pub fn save_and_raw(r: &dyn Runner) -> io::Result<String> {
    let saved = r.run(&["-g"])?.trim().to_string();
    if let Err(e) = r.run(&["raw", "-echo"]) {
        // A failed or timed-out switch may still have changed the terminal, and the caller
        // gets no saved state to restore with. The switch's error is the one worth reporting.
        r.run(&[&saved]).ok();
        return Err(e);
    }
    Ok(saved)
}

/// Puts back the settings `save_and_raw` returned.
pub fn restore(r: &dyn Runner, saved: &str) -> io::Result<()> {
    r.run(&[saved]).map(|_| ())
}

/// The terminal's size as (cols, rows) from `stty size`, or `None` when it fails or
/// reports something other than two positive numbers.
pub fn size(r: &dyn Runner) -> Option<(u16, u16)> {
    let text = r.run(&["size"]).ok()?;
    let mut words = text.split_whitespace().map(str::parse::<u16>);
    let (Some(Ok(rows)), Some(Ok(cols)), None) = (words.next(), words.next(), words.next()) else {
        return None;
    };
    (rows > 0 && cols > 0).then_some((cols, rows))
}

/// How long to wait before trying again when the terminal says it is not ready.
const NOT_READY_WAIT: Duration = Duration::from_millis(5);

/// How long a write may go without taking a byte, hearing "not ready", before it is given up
/// on.
const WRITE_DEADLINE: Duration = Duration::from_secs(2);

/// Writes all of `bytes` to `out` and flushes it, waiting while `out` says it is not ready
/// (a tty another program left non-blocking), for at most `WRITE_DEADLINE` without progress.
/// Any other error ends it at once.
pub fn write_all_blocking(out: &mut dyn Write, bytes: &[u8]) -> io::Result<()> {
    write_all_within(out, bytes, WRITE_DEADLINE, NOT_READY_WAIT)
}

/// `write_all_blocking` with the no-progress limit `deadline` and the pause `wait` between
/// tries. Every byte taken, and a flush, starts the limit over.
fn write_all_within(
    out: &mut dyn Write,
    bytes: &[u8],
    deadline: Duration,
    wait: Duration,
) -> io::Result<()> {
    let mut give_up = Instant::now() + deadline;
    let mut rest = bytes;
    while !rest.is_empty() {
        match out.write(rest) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => {
                rest = rest.get(n..).unwrap_or_default();
                give_up = Instant::now() + deadline;
            }
            Err(e) => retry_or_fail(e, give_up, wait)?,
        }
    }
    loop {
        match out.flush() {
            Ok(()) => return Ok(()),
            Err(e) => retry_or_fail(e, give_up, wait)?,
        }
    }
}

/// Sleeps `wait` and returns `Ok` for an interruption or a "not ready" before `give_up`; any
/// other error, or a "not ready" after it, comes back as the error.
fn retry_or_fail(e: io::Error, give_up: Instant, wait: Duration) -> io::Result<()> {
    match e.kind() {
        io::ErrorKind::Interrupted => Ok(()),
        io::ErrorKind::WouldBlock if Instant::now() < give_up => {
            thread::sleep(wait);
            Ok(())
        }
        _ => Err(e),
    }
}

/// Starts a thread that reads `input` in chunks and hands each non-empty chunk to `send`.
/// The thread ends at end of input, on a read error other than an interruption or "not
/// ready", or when `send` returns false. Fails only if the thread cannot be started.
pub fn spawn_reader<R, F>(mut input: R, mut send: F) -> io::Result<()>
where
    R: Read + Send + 'static,
    F: FnMut(Vec<u8>) -> bool + Send + 'static,
{
    thread::Builder::new()
        .name("ccworld-stdin".to_string())
        .spawn(move || {
            // Large enough for a burst of pasted text in a few reads.
            let mut buf = [0u8; 4096];
            loop {
                let n = match input.read(&mut buf) {
                    Ok(0) => return,
                    Ok(n) => n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    // A tty another program left O_NONBLOCK answers "nothing yet" this way;
                    // giving up here would end all input for the run.
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(NOT_READY_WAIT);
                        continue;
                    }
                    Err(_) => return,
                };
                let Some(chunk) = buf.get(..n) else { return };
                if !send(chunk.to_vec()) {
                    return;
                }
            }
        })
        .map(|_| ())
}
