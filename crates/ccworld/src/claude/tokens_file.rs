//! The token history's file: `<state>/tokens/history.json`, its lock, and what is done with a
//! file that cannot be read (docs/decisions/0045).
//!
//! Every writer holds [`Lock`] from loading to saving; loading, saving and setting a file
//! aside take it as proof. A writer that stays may keep the loaded reply ids out of memory, in
//! an unnamed file of the same folder ([`ids_file`]).
//!
//! Must not know: how transcripts are read, what is counted, pixels.

use crate::sys::{ensure_private_dir, open_for_read, write_atomic_by};
use crate::tokens::{History, Ledger, Scratch};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant, UNIX_EPOCH};

mod codec;
mod emit;
mod fixed;
pub mod report;
mod scratch;
mod spend_codec;

pub use scratch::ids_file;

/// The format written; a file of any other is set aside.
pub const VERSION: u64 = 1;

/// The largest file read: about two million reply ids.
pub const MAX_FILE: u64 = 64 << 20;

/// How much of the file is read at a time: a read that stays out of the way of the memory a
/// history takes, and large enough that reading is a small part of the time.
const WINDOW: usize = 64 << 10;

const FILE: &str = "history.json";
const LOCK: &str = "lock";
const BAD: &str = "history.json.bad-";

/// How many set-aside files are kept.
const KEEP_BAD: usize = 3;

/// The longest a writer may be asked to wait for the lock, a day, so that the deadline can
/// never overflow an `Instant`.
const MAX_WAIT_MS: u64 = 86_400_000;

/// How often a waiting writer tries the lock again.
const RETRY: Duration = Duration::from_millis(10);

/// What [`load_into`] found.
#[derive(Debug, PartialEq, Eq)]
pub enum Loaded {
    /// There is no history yet.
    Missing,
    /// The history and the ledger that goes with it.
    Ok(History, Ledger),
    /// The file was damaged, too big or of another version, and now has this name.
    SetAside(PathBuf),
}

/// The file's inode, length and modification time in milliseconds: when it differs from the
/// one a writer last saw, another writer has saved since.
pub type Stamp = (u64, u64, u64);

/// The exclusive right to load and save the history, until dropped.
#[derive(Debug)]
pub struct Lock {
    /// The open lock file.
    file: File,
}

/// Unlocks before the file closes. The lock belongs to the open file description, which a
/// child forked elsewhere in the process shares until it execs, so closing alone could leave
/// it held (issue #271).
impl Drop for Lock {
    fn drop(&mut self) {
        // Nothing more can be done here; the close that follows still releases it once every
        // copy of the descriptor is gone.
        self.file.unlock().ok();
    }
}

/// `<state>/tokens`.
pub fn dir(state_dir: &Path) -> PathBuf {
    state_dir.join("tokens")
}

/// Takes the lock in `dir`, made private to `uid` first, waiting up to `wait_ms` (0: one
/// try). `None` if another writer still holds it.
pub fn lock(dir: &Path, uid: u32, wait_ms: u64) -> io::Result<Option<Lock>> {
    ensure_private_dir(dir, uid)?;
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(dir.join(LOCK))?;
    let until = Instant::now() + Duration::from_millis(wait_ms.min(MAX_WAIT_MS));
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(Lock { file })),
            Err(TryLockError::Error(e)) => return Err(e),
            Err(TryLockError::WouldBlock) if Instant::now() >= until => return Ok(None),
            Err(TryLockError::WouldBlock) => sleep(RETRY),
        }
    }
}

/// Reads the history in `dir`. A file that cannot be decoded is renamed aside with `now_ms`
/// in its name, only the newest three of those are kept, and the caller rebuilds. The
/// ledger's ids go to room `scratch` makes, or stay in memory when it makes none.
/// `Err` only when the file cannot be read or set aside.
pub fn load_into(
    _held: &Lock,
    dir: &Path,
    now_ms: u64,
    scratch: &dyn Fn() -> Option<Box<dyn Scratch>>,
) -> io::Result<Loaded> {
    let path = dir.join(FILE);
    let decoded = match open_for_read(&path)? {
        Some(mut file) => codec::decode_into(&mut file, MAX_FILE, WINDOW, scratch)?,
        None => None,
    };
    if let Some((history, ledger)) = decoded {
        return Ok(Loaded::Ok(history, ledger));
    }
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Loaded::Missing),
        other => other?,
    };
    let aside = dir.join(format!("{BAD}{now_ms}"));
    fs::rename(&path, &aside)?;
    prune(dir)?;
    Ok(Loaded::SetAside(aside))
}

/// [`load_into`] with the ids in memory.
#[cfg(test)]
pub fn load(held: &Lock, dir: &Path, now_ms: u64) -> io::Result<Loaded> {
    load_into(held, dir, now_ms, &|| None)
}

/// The history in `dir` as last saved, read without the lock. A save replaces the file in one
/// step, so this sees the old file or the new, never a part. `None` when there is no file or
/// it cannot be decoded; unlike [`load_into`] it never sets a file aside.
pub fn read_saved(dir: &Path) -> Option<History> {
    let mut file = open_for_read(&dir.join(FILE)).ok()??;
    codec::history_stream(&mut file, MAX_FILE, WINDOW).ok()?
}

/// When the history in `dir` was last saved, in milliseconds since the epoch: its modification
/// time. `None` when there is no file or its time cannot be read or is before the epoch.
pub fn saved_at_ms(dir: &Path) -> Option<u64> {
    let modified = fs::metadata(dir.join(FILE)).ok()?.modified().ok()?;
    let since = modified.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

/// Replaces the history in `dir` in one step; the stamp of what was written. Text longer than
/// [`MAX_FILE`] never replaces the file, since [`load_into`] would set such a file aside: the
/// error is of kind `FileTooLarge`, the old file stays, and the caller goes on counting in
/// memory.
pub fn save(held: &Lock, dir: &Path, history: &History, ledger: &Ledger) -> io::Result<Stamp> {
    save_capped(held, dir, history, ledger, MAX_FILE)
}

/// [`save`] with the cap given, so that a test need not build 64 MiB.
fn save_capped(
    _held: &Lock,
    dir: &Path,
    history: &History,
    ledger: &Ledger,
    cap: u64,
) -> io::Result<Stamp> {
    write_atomic_by(&dir.join(FILE), 0o600, |file| {
        let mut out = Capped {
            out: BufWriter::new(file),
            left: cap,
        };
        codec::write(history, ledger, &mut out)?;
        out.flush()
    })?;
    stamp(dir).ok_or_else(|| ErrorKind::NotFound.into())
}

/// Refuses, as `FileTooLarge`, the write that would take its output past `left` bytes.
struct Capped<W> {
    out: W,
    left: u64,
}

impl<W: Write> Write for Capped<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() as u64 > self.left {
            return Err(ErrorKind::FileTooLarge.into());
        }
        let written = self.out.write(bytes)?;
        self.left -= written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// The stamp of the history in `dir`, if there is one.
pub fn stamp(dir: &Path) -> Option<Stamp> {
    let meta = fs::metadata(dir.join(FILE)).ok()?;
    let mtime_ms = meta.mtime().saturating_mul(1000) + meta.mtime_nsec() / 1_000_000;
    Some((meta.ino(), meta.len(), u64::try_from(mtime_ms).unwrap_or(0)))
}

/// Removes all but the newest [`KEEP_BAD`] set-aside files.
fn prune(dir: &Path) -> io::Result<()> {
    let mut bad: Vec<(u64, PathBuf)> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let ms = name.to_str()?.strip_prefix(BAD)?.parse().ok()?;
            Some((ms, entry.path()))
        })
        .collect();
    bad.sort_unstable();
    let extra = bad.len().saturating_sub(KEEP_BAD);
    for (_, path) in bad.into_iter().take(extra) {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod detail_tests;
#[cfg(test)]
mod fields_tests;
#[cfg(test)]
mod read_tests;
#[cfg(test)]
mod tests;
