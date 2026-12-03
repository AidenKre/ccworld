//! Raw mode through `stty` (from PATH, then /bin/stty), `run_with_deadline`, the stdin thread,
//! and the bytes that enter and leave the full screen.
//!
//! Must not know: kitty remote control.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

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

/// Alternate screen, hidden cursor, focus reports, in-band resize reports (mode 2048), then
/// the cursor home and the screen cleared.
pub const ENTER: &[u8] = b"\x1b[?1049h\x1b[?25l\x1b[?1004h\x1b[?2048h\x1b[H\x1b[2J";

/// Undoes `ENTER` in reverse order and resets colours, so the shell gets back the screen it
/// had.
pub const LEAVE: &[u8] = b"\x1b[?2048l\x1b[?1004l\x1b[?25h\x1b[?1049l\x1b[0m";

/// Runs `program` with `args` and returns its standard output once it exits with status 0.
/// Its standard input is this process's own when `stdin_tty` is true (so `stty` acts on the
/// terminal), else empty; its standard error is discarded.
///
/// Fails with the spawn error, with `ErrorKind::Other` on a non-zero exit, or with
/// `ErrorKind::TimedOut` once `deadline` has passed; the child is then killed and reaped
/// before this returns.
pub fn run_with_deadline(
    program: &str,
    args: &[&str],
    stdin_tty: bool,
    deadline: Duration,
) -> io::Result<String> {
    let mut child = spawn(program, args, stdin_tty)?;
    // Read on a thread of its own: a child that fills the pipe would otherwise block until
    // the deadline instead of exiting.
    let out = child.stdout.take();
    let reader = thread::Builder::new()
        .name("ccworld-run".to_string())
        .spawn(move || {
            let mut text = String::new();
            match out {
                Some(mut out) => out.read_to_string(&mut text).map(|_| text),
                None => Ok(text),
            }
        })?;
    let status = wait_until(&mut child, deadline)
        .map_err(|e| io::Error::new(e.kind(), format!("{program}: {e}")))?;
    let text = reader
        .join()
        .map_err(|_| io::Error::other(format!("{program}: output reader stopped")))??;
    if status.success() {
        Ok(text)
    } else {
        Err(io::Error::other(format!("{program} exited with {status}")))
    }
}

fn spawn(program: &str, args: &[&str], stdin_tty: bool) -> io::Result<Child> {
    let stdin = if stdin_tty {
        Stdio::inherit()
    } else {
        Stdio::null()
    };
    Command::new(program)
        .args(args)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

/// Waits for `child` to exit; past `deadline` kills it, reaps it and fails with `TimedOut`.
fn wait_until(child: &mut Child, deadline: Duration) -> io::Result<ExitStatus> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if start.elapsed() >= deadline {
            // Fails only if the child exited since `try_wait`; `wait` reaps it either way.
            match child.kill() {
                Ok(()) | Err(_) => {}
            }
            child.wait()?;
            return Err(io::Error::new(io::ErrorKind::TimedOut, "deadline passed"));
        }
        thread::sleep(POLL);
    }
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
    /// Finds `stty`: the first absolute directory on `path_var` (the PATH value) holding one,
    /// else `/bin/stty`. `exists` says whether a file is there, so tests need no real files.
    /// Fails with `ErrorKind::NotFound` and words saying stty was not found.
    pub fn locate(
        path_var: Option<&str>,
        exists: &dyn Fn(&Path) -> bool,
    ) -> io::Result<SttyRunner> {
        // Empty and relative entries would resolve against the current directory.
        let on_path = path_var
            .into_iter()
            .flat_map(|p| p.split(':'))
            .filter(|dir| dir.starts_with('/'))
            .map(|dir| Path::new(dir).join("stty"));
        let program = on_path
            .chain(std::iter::once(PathBuf::from(BIN_STTY)))
            .find(|p| exists(p))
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
/// saved settings (`stty -g`, trimmed) for `restore`. Nothing is switched if saving fails.
pub fn save_and_raw(r: &dyn Runner) -> io::Result<String> {
    let saved = r.run(&["-g"])?.trim().to_string();
    r.run(&["raw", "-echo"])?;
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

/// Starts a thread that reads `input` in chunks and hands each non-empty chunk to `send`.
/// The thread ends at end of input, on a read error other than an interruption, or when
/// `send` returns false. Fails only if the thread cannot be started.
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
                    Err(_) => return,
                };
                if !send(buf.get(..n).unwrap_or_default().to_vec()) {
                    return;
                }
            }
        })
        .map(|_| ())
}
