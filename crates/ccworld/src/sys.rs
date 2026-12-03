//! System calls the rest goes through: `read_capped` (a regular file, under a size cap),
//! `run_with_deadline`, `ensure_private_dir`, `write_atomic`. This is the only module of the
//! crate that reads a file whole or starts a process, so every such read is capped and every
//! process has a deadline.
//!
//! Must not know: file formats.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// How often a running child is checked for having exited.
const POLL: Duration = Duration::from_millis(5);

/// The number in the next temp file name, shared by every writer in the process.
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// How many taken temp names one write steps over before it gives up.
const TEMP_TRIES: u64 = 64;

/// Reads `path` as UTF-8 text if it is a regular file (after following links) of at most `max`
/// bytes.
///
/// `Ok(None)` when the path is missing, is not a regular file, holds more than `max` bytes or
/// is not UTF-8; `Err` only for other I/O errors. A FIFO or a device is never opened, so a
/// planted link to one cannot block or feed an endless read.
pub fn read_capped(path: &Path, max: u64) -> io::Result<Option<String>> {
    Ok(read_capped_bytes(path, max)?.and_then(|bytes| String::from_utf8(bytes).ok()))
}

/// [`read_capped`] without the UTF-8 check.
pub fn read_capped_bytes(path: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    let meta = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    if !meta.is_file() {
        return Ok(None);
    }
    let file = File::open(path)?;
    // One byte past the cap tells a file of exactly `max` bytes from a longer one, including
    // one that grew after the `metadata` call.
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= max).then_some(bytes))
}

/// What a finished process left behind.
#[derive(Debug)]
pub struct Spawned {
    /// The exit code; `None` if a signal ended the process.
    pub status: Option<i32>,
    /// Everything it wrote to standard output.
    pub stdout: Vec<u8>,
}

/// Runs `program` with `args`, feeding it `stdin` (or a closed standard input), and collects
/// its standard output. Standard error is discarded.
///
/// Fails with `ErrorKind::TimedOut` if the process has not exited and closed its output within
/// `deadline`; the process is then killed and reaped, so no zombie is left behind. A program
/// that cannot be started is an `Err` of its own kind.
pub fn run_with_deadline(
    program: &str,
    args: &[&str],
    stdin: Option<&[u8]>,
    deadline: Duration,
) -> io::Result<Spawned> {
    let end = Instant::now() + deadline;
    let mut child = Command::new(program)
        .args(args)
        .stdin(stdin.map_or_else(Stdio::null, |_| Stdio::piped()))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // Both pipes are served from threads: a child that fills its output pipe before reading
    // all of its input would otherwise deadlock with us.
    if let (Some(bytes), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let bytes = bytes.to_vec();
        thread::spawn(move || {
            // A child that exits without reading its input is not our failure.
            pipe.write_all(&bytes).ok();
        });
    }
    let (tx, rx) = mpsc::channel();
    if let Some(mut out) = child.stdout.take() {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let read = out.read_to_end(&mut bytes).map(|_| bytes);
            // The receiver is gone only after a timeout, when nobody wants the output.
            tx.send(read).ok();
        });
    }
    let status = wait_until(&mut child, end)?;
    // A grandchild can keep the output pipe open after the child exits, so the read is
    // bounded by the same deadline.
    let left = end.saturating_duration_since(Instant::now());
    let stdout = rx.recv_timeout(left).map_err(|_| ErrorKind::TimedOut)??;
    Ok(Spawned {
        status: status.code(),
        stdout,
    })
}

/// Waits for `child` to exit, polling every [`POLL`]; at `end` kills and reaps it and fails
/// with `TimedOut`.
fn wait_until(child: &mut Child, end: Instant) -> io::Result<ExitStatus> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() >= end {
            child.kill()?;
            child.wait()?;
            return Err(ErrorKind::TimedOut.into());
        }
        thread::sleep(POLL);
    }
}

/// Creates `path` and its missing parents with mode 0700, then checks that `path` is a real
/// directory (not a link), owned by `uid` and writable by nobody else.
///
/// The state directory may sit somewhere shared, where another user could have made it
/// first, open to all, and planted links in it; a directory that fails the check is an `Err`
/// of kind `PermissionDenied` and must not be used.
pub fn ensure_private_dir(path: &Path, uid: u32) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    let meta = fs::symlink_metadata(path)?;
    let problem = if !meta.file_type().is_dir() {
        "is not a directory"
    } else if meta.uid() != uid {
        "belongs to another user"
    } else if meta.mode() & 0o022 != 0 {
        "can be written by other users"
    } else {
        return Ok(());
    };
    let message = format!("{} {problem}", path.display());
    Err(io::Error::new(ErrorKind::PermissionDenied, message))
}

/// Replaces `path` with `bytes` in one step, leaving it with `mode`: readers see the old file
/// or the new one, never a part.
///
/// The bytes go to `<name>.<pid>.<n>.tmp` beside `path`, created only if nothing is there
/// (so a planted link is never followed and concurrent writers never share one), synced,
/// then renamed over `path`. The temp file is removed if any step fails.
pub fn write_atomic(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let Some(name) = path.file_name() else {
        return Err(ErrorKind::InvalidInput.into());
    };
    let mut options = OpenOptions::new();
    options.write(true).create_new(true).mode(mode);
    let mut tries = 1;
    let (tmp, mut file) = loop {
        let n = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut tmp_name = name.to_os_string();
        tmp_name.push(format!(".{}.{n}.tmp", std::process::id()));
        let tmp = path.with_file_name(tmp_name);
        match options.open(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == ErrorKind::AlreadyExists && tries < TEMP_TRIES => tries += 1,
            Err(e) => return Err(e),
        }
    };
    // The umask may have narrowed the mode given at creation.
    let written = file
        .set_permissions(Permissions::from_mode(mode))
        .and_then(|()| file.write_all(bytes))
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&tmp, path));
    if written.is_err() {
        // The write's own error is the one worth reporting.
        fs::remove_file(&tmp).ok();
    }
    written
}

#[cfg(test)]
mod tests;
