//! System calls the rest goes through: `read_capped` (a regular file, under a size cap),
//! `run_with_deadline`, `start`, `ensure_private_dir`, `write_atomic`, `create_once`. This is the only module of the
//! crate that reads a file whole or starts a process, so every such read is capped and every
//! process has a deadline.
//!
//! Must not know: file formats.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// How often a running child is checked for having exited.
const POLL: Duration = Duration::from_millis(5);

/// The number in the next temp file name, shared by every writer in the process.
pub(crate) static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// How many taken temp names one write steps over before it gives up.
const TEMP_TRIES: u64 = 64;

/// The most a child may write to standard output: far above a full `ps` listing, and small
/// enough that a runaway child cannot fill memory before its deadline.
const MAX_STDOUT: u64 = 8 << 20;

/// Reads `path` as UTF-8 text if it is a regular file (after following links) of at most `max`
/// bytes.
///
/// `Ok(None)` when the path is missing, is not a regular file, holds more than `max` bytes or
/// is not UTF-8, including when the file vanishes while it is read; `Err` only for other I/O
/// errors, such as a symlink loop, on which a caller skips the file and says so rather than
/// stopping. A FIFO or a device is never opened, so a planted link to one cannot block or
/// feed an endless read.
pub fn read_capped(path: &Path, max: u64) -> io::Result<Option<String>> {
    Ok(read_capped_bytes(path, max)?.and_then(|bytes| String::from_utf8(bytes).ok()))
}

/// [`read_capped`] without the UTF-8 check.
pub fn read_capped_bytes(path: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    match read_regular(path, max) {
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        other => other,
    }
}

fn read_regular(path: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    read_regular_after_stat(path, max, || {})
}

/// `read_regular`, running `between` after the type check and before the open: the window in
/// which another user can swap the path for a FIFO.
fn read_regular_after_stat(
    path: &Path,
    max: u64,
    between: impl FnOnce(),
) -> io::Result<Option<Vec<u8>>> {
    if !fs::metadata(path)?.is_file() {
        return Ok(None);
    }
    between();
    // The check above can be stale by now, so the open must not block and the type is checked
    // again on the handle.
    match open_regular(path)? {
        Some(mut file) => read_up_to(&mut file, max),
        None => Ok(None),
    }
}

/// `O_NONBLOCK` as `open(2)` takes it: 0o4000 in Linux's `fcntl.h`, 0x4 in macOS's
/// `sys/fcntl.h`. `std` has no name for it and the crate takes no `libc`.
#[cfg(target_os = "linux")]
const O_NONBLOCK: i32 = 0o4000;
/// `O_NONBLOCK` as `open(2)` takes it: 0o4000 in Linux's `fcntl.h`, 0x4 in macOS's
/// `sys/fcntl.h`. `std` has no name for it and the crate takes no `libc`.
#[cfg(target_os = "macos")]
const O_NONBLOCK: i32 = 0x4;

/// Opens `path` for reading if it is a regular file (after following links).
///
/// `Ok(None)` when the path is missing or is not a regular file. The open does not block, and
/// the type is checked on the open handle, so a path swapped for a FIFO between a check and
/// the open cannot freeze the caller.
pub fn open_regular(path: &Path) -> io::Result<Option<File>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    // O_NONBLOCK does not change reads of a regular file, so the handle is safe to hand out.
    Ok(file.metadata()?.is_file().then_some(file))
}

/// Reads `reader` to its end if that is at most `max` bytes; `None` if there is more.
fn read_up_to(reader: &mut impl Read, max: u64) -> io::Result<Option<Vec<u8>>> {
    // One byte past the cap tells exactly `max` bytes from more, including a file that grew
    // after it was checked.
    let mut bytes = Vec::new();
    reader.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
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
/// `deadline`; the process is then killed and reaped, so no zombie is left behind. More than
/// 8 MiB of output is `InvalidData`. A program that cannot be started is an
/// `Err` of its own kind. A grandchild that keeps the pipes open is not killed, and the
/// threads serving them live as long as it does, so this is not for programs that daemonize.
pub fn run_with_deadline(
    program: &str,
    args: &[&str],
    stdin: Option<&[u8]>,
    deadline: Duration,
) -> io::Result<Spawned> {
    let mut started = start(program, args, stdin, deadline)?;
    let status = wait_until(&mut started.child, started.end)?;
    // A grandchild can keep the output pipe open after the child exits, so the read is
    // bounded by the same deadline.
    let left = started.end.saturating_duration_since(Instant::now());
    let output = started.output.recv_timeout(left);
    let (read, _) = output.map_err(|_| ErrorKind::TimedOut)?;
    Ok(Spawned {
        status: status.code(),
        stdout: read?,
    })
}

/// A process started and not yet collected. Dropping it kills and reaps it.
pub struct Started {
    child: Child,
    /// What the child wrote, and when it closed its output.
    output: mpsc::Receiver<(io::Result<Vec<u8>>, Instant)>,
    from: Instant,
    end: Instant,
    ran: Duration,
}

/// [`run_with_deadline`] without the wait: the same child, to be collected later.
pub fn start(
    program: &str,
    args: &[&str],
    stdin: Option<&[u8]>,
    deadline: Duration,
) -> io::Result<Started> {
    let from = Instant::now();
    let end = from.checked_add(deadline).ok_or(ErrorKind::InvalidInput)?;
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
    let (tx, output) = mpsc::channel();
    if let Some(mut out) = child.stdout.take() {
        thread::spawn(move || {
            let read = match read_up_to(&mut out, MAX_STDOUT) {
                Ok(Some(bytes)) => Ok(bytes),
                // Draining lets the child finish instead of blocking on a full pipe.
                Ok(None) => {
                    io::copy(&mut out, &mut io::sink()).and(Err(ErrorKind::InvalidData.into()))
                }
                Err(e) => Err(e),
            };
            // The receiver is gone only after the child has been given up on.
            tx.send((read, Instant::now())).ok();
        });
    }
    Ok(Started {
        child,
        output,
        from,
        end,
        ran: Duration::ZERO,
    })
}

impl Started {
    /// The outcome as [`run_with_deadline`] gives it, once; `None` while the process still
    /// runs within its deadline. Never waits: dropping `self` ends a late process.
    pub fn try_finish(&mut self) -> Option<io::Result<Spawned>> {
        let late = Instant::now() >= self.end;
        let status = match self.child.try_wait() {
            Ok(Some(status)) => status,
            Ok(None) => return late.then(|| Err(ErrorKind::TimedOut.into())),
            Err(e) => return Some(Err(e)),
        };
        match self.output.try_recv() {
            Ok((read, closed)) => {
                self.ran = closed.saturating_duration_since(self.from);
                let status = status.code();
                Some(read.map(|stdout| Spawned { status, stdout }))
            }
            Err(mpsc::TryRecvError::Empty) if !late => None,
            Err(_) => Some(Err(ErrorKind::TimedOut.into())),
        }
    }

    /// From its start until it closed its output; zero until [`Started::try_finish`] has
    /// given that output.
    pub fn ran(&self) -> Duration {
        self.ran
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        // For a child already reaped neither call signals anything.
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

/// Starts `program` with `args` in `directory` and `env` alone, and returns at once. It has no
/// standard input and discards its output, so nothing of it reaches the terminal, and it leads a
/// process group of its own, so a signal sent to ccworld's does not reach it. A thread reaps it
/// when it ends. `Err` when it cannot be started. No shell is involved: each argument is passed
/// as it is.
pub fn spawn_detached(
    program: &Path,
    args: &[String],
    directory: &Path,
    env: &BTreeMap<String, String>,
) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    let mut child = Command::new(program)
        .args(args)
        .current_dir(directory)
        .env_clear()
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    thread::spawn(move || {
        child.wait().ok();
    });
    Ok(())
}

/// Runs `program` with the one argument `arg`, `home` as its whole environment and `input` as
/// its standard input, and says how long it took from start to exit. Its output is discarded.
/// It is waited for without a deadline or a poll, which would be part of the time: this is for
/// timing ccworld's own commands. A program that cannot be started or does not end with 0 is
/// an `Err`.
pub fn time_run(program: &Path, arg: &str, home: &Path, input: &[u8]) -> io::Result<Duration> {
    let from = Instant::now();
    let mut child = Command::new(program)
        .arg(arg)
        .env_clear()
        .env("HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // The pipe closes when `stdin` is dropped, which is the child's end of input.
    let written = child
        .stdin
        .take()
        .map_or(Ok(()), |mut stdin| stdin.write_all(input));
    let status = child.wait()?;
    let took = from.elapsed();
    written?;
    if !status.success() {
        return Err(io::Error::other(format!("{arg} ended with {status}")));
    }
    Ok(took)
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
/// directory (not a link), owned by `uid` and closed to group and others, and that every
/// directory above it (after resolving links) belongs to `uid` or root and is writable by
/// nobody else unless it is sticky, as `/tmp` is.
///
/// The state directory may sit somewhere shared, where another user could have made it, or a
/// parent of it, first and open to all, then planted or swapped in links; a directory that
/// fails the check is an `Err` of kind `PermissionDenied` and must not be used.
pub fn ensure_private_dir(path: &Path, uid: u32) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    let meta = fs::symlink_metadata(path)?;
    let problem = if !meta.file_type().is_dir() {
        "is not a directory".to_string()
    } else if meta.uid() != uid {
        "belongs to another user".to_string()
    } else if meta.mode() & 0o077 != 0 {
        // The user can fix this one themselves, and the hook and status line paths show
        // nothing of the error, so say how.
        format!(
            "can be read or written by other users (chmod 700 {})",
            path.display()
        )
    } else {
        return check_ancestors(path, uid);
    };
    Err(denied(path, &problem))
}

/// Checks every directory above `path`, so that nobody else can move `path` away and put a
/// link in its place.
fn check_ancestors(path: &Path, uid: u32) -> io::Result<()> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    for dir in fs::canonicalize(parent)?.ancestors() {
        let meta = fs::metadata(dir)?;
        if meta.uid() != uid && meta.uid() != 0 {
            return Err(denied(dir, "belongs to another user"));
        }
        if meta.mode() & 0o022 != 0 && meta.mode() & 0o1000 == 0 {
            return Err(denied(
                dir,
                "can be written by other users and is not sticky",
            ));
        }
    }
    Ok(())
}

fn denied(path: &Path, problem: &str) -> io::Error {
    let message = format!("{} {problem}", path.display());
    io::Error::new(ErrorKind::PermissionDenied, message)
}

/// Replaces `path` with `bytes` in one step, leaving it with `mode`: readers see the old file
/// or the new one, never a part.
///
/// The bytes go to `<name>.<pid>.<n>.tmp` beside `path`, created only if nothing is there
/// (so a planted link is never followed and concurrent writers never share one), synced,
/// then renamed over `path`. The temp file is removed if any step fails.
pub fn write_atomic(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    write_atomic_with(path, mode, true, |file| file.write_all(bytes))
}

/// [`write_atomic`] without the sync, for files that are rewritten constantly and lost
/// without harm: a crash may leave the old content or an empty file, never a part.
pub(crate) fn write_atomic_unsynced(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    write_atomic_with(path, mode, false, |file| file.write_all(bytes))
}

/// [`write_atomic`] with the content written by `content`, so that a large file need not be
/// built in memory first. An error from `content` is returned, and the old file stays.
pub(crate) fn write_atomic_by(
    path: &Path,
    mode: u32,
    content: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    write_atomic_with(path, mode, true, content)
}

fn write_atomic_with(
    path: &Path,
    mode: u32,
    sync: bool,
    content: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let Some(name) = path.file_name() else {
        return Err(ErrorKind::InvalidInput.into());
    };
    let (tmp, mut file) = create_temp(path, name, mode, &TEMP_SEQ)?;
    // The umask may have narrowed the mode given at creation.
    let written = file
        .set_permissions(Permissions::from_mode(mode))
        .and_then(|()| content(&mut file))
        .and_then(|()| if sync { file.sync_all() } else { Ok(()) })
        .and_then(|()| fs::rename(&tmp, path));
    if written.is_ok() && sync {
        // The file is already in place; a platform that cannot sync a directory loses nothing.
        sync_dir(parent_dir(path)).ok();
    }
    if written.is_err() {
        // The write's own error is the one worth reporting.
        fs::remove_file(&tmp).ok();
    }
    written
}

/// Writes `bytes` to `path` with `mode` only if nothing is there: `false` when something is, a
/// link or a directory included, and that is left as it is. The file appears whole or not at
/// all.
///
/// The bytes go to a temp file beside `path` as for [`write_atomic`], which is then linked to
/// `path`, so a file made there meanwhile is never replaced.
pub fn create_once(path: &Path, bytes: &[u8], mode: u32) -> io::Result<bool> {
    let Some(name) = path.file_name() else {
        return Err(ErrorKind::InvalidInput.into());
    };
    let (tmp, mut file) = create_temp(path, name, mode, &TEMP_SEQ)?;
    // The umask may have narrowed the mode given at creation.
    let linked = file
        .set_permissions(Permissions::from_mode(mode))
        .and_then(|()| file.write_all(bytes))
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::hard_link(&tmp, path));
    // A temp file left behind costs nothing worth failing for.
    fs::remove_file(&tmp).ok();
    match linked {
        Ok(()) => {
            // The file is already in place; a platform that cannot sync a directory loses
            // nothing.
            sync_dir(parent_dir(path)).ok();
            Ok(true)
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

/// The directory a file is renamed into: `path`'s parent, or the current directory for a bare
/// file name.
fn parent_dir(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

/// Syncs directory `dir`, so a crash cannot undo a rename into it.
fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

/// Creates `<name>.<pid>.<n>.tmp` beside `path` with `mode`, taking `n` from `seq` and
/// stepping over at most [`TEMP_TRIES`] names that already exist.
pub(crate) fn create_temp(
    path: &Path,
    name: &OsStr,
    mode: u32,
    seq: &AtomicU64,
) -> io::Result<(PathBuf, File)> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true).mode(mode);
    let mut tries = 1;
    loop {
        let n = seq.fetch_add(1, Ordering::Relaxed);
        let mut tmp_name = name.to_os_string();
        tmp_name.push(format!(".{}.{n}.tmp", std::process::id()));
        let tmp = path.with_file_name(tmp_name);
        match options.open(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists && tries < TEMP_TRIES => tries += 1,
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests;
