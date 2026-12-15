//! Test helpers: `TempDir`, a scratch directory whose path is short enough to hold a unix
//! socket, for this crate's own tests; `Screen`, a strict model of the screen ccworld's
//! output leaves; and `StandIn`, the real adapter on such a screen. The last two are also
//! built with the `testutil` feature so the app's tests can read what a person would see
//! (docs/decisions/0008).
//!
//! Must not know: the app's types.

mod screen;
mod stand_in;
#[cfg(test)]
mod tests;

pub use screen::{Screen, Shown, width};
pub use stand_in::StandIn;

#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::{AtomicU32, Ordering};

#[cfg(test)]
static NEXT: AtomicU32 = AtomicU32::new(0);

/// The longest base directory that leaves room for `ccw-<pid>-<n>/kitty-<pid>` below it; a
/// build tree's own temp dir (cargo-mutants sets `TMPDIR` inside the tree) can be longer.
#[cfg(test)]
const MAX_BASE: usize = 60;

/// `dir` when a socket can be bound below it, else `/tmp`.
#[cfg(test)]
fn short_base(dir: &Path) -> PathBuf {
    if dir.as_os_str().len() <= MAX_BASE {
        dir.to_path_buf()
    } else {
        PathBuf::from("/tmp")
    }
}

/// A fresh directory under `std::env::temp_dir()`, or under `/tmp` when that is too long to
/// leave room for a socket name, removed with everything in it on drop. It is named
/// `ccw-<pid>-<n>`, so a socket path inside it stays under the 100-byte limit for unix sockets.
#[cfg(test)]
pub struct TempDir {
    path: PathBuf,
}

#[cfg(test)]
impl TempDir {
    /// Creates a directory that no other `TempDir` alive at the same time shares.
    ///
    /// # Panics
    ///
    /// If the directory cannot be made; the message names `tag`.
    pub fn new(tag: &str) -> TempDir {
        TempDir::under(&std::env::temp_dir(), tag)
    }

    /// [`TempDir::new`] with `base` in place of the system's temp directory.
    ///
    /// # Panics
    ///
    /// If the directory cannot be made; the message names `tag`.
    pub fn under(base: &Path, tag: &str) -> TempDir {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = short_base(base).join(format!("ccw-{}-{n}", std::process::id()));
        // A directory of this name can only be left over from an earlier process with our pid.
        match fs::remove_dir_all(&path) {
            Ok(()) | Err(_) => {}
        }
        fs::create_dir(&path).unwrap_or_else(|e| panic!("TempDir for {tag}: {e}"));
        TempDir { path }
    }

    /// The directory.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes `text` to `rel` inside the directory, creating missing parent directories, and
    /// returns the file's full path.
    ///
    /// # Panics
    ///
    /// If a directory or the file cannot be written.
    pub fn write(&self, rel: &str, text: &str) -> PathBuf {
        let file = self.path.join(rel);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&file, text).unwrap();
        file
    }
}

#[cfg(test)]
impl Drop for TempDir {
    fn drop(&mut self) {
        // Cleanup failing must not fail a test that already passed.
        match fs::remove_dir_all(&self.path) {
            Ok(()) | Err(_) => {}
        }
    }
}

#[test]
fn a_long_base_directory_still_holds_a_bindable_socket() {
    let long = PathBuf::from(format!("/var/{}", "x".repeat(150)));
    let dir = TempDir::under(&long, "long");
    assert_eq!(dir.path().parent(), Some(Path::new("/tmp")));
    assert!(std::os::unix::net::UnixListener::bind(dir.path().join("kitty-123456")).is_ok());
    let at_limit = PathBuf::from("a".repeat(MAX_BASE));
    assert_eq!(short_base(&at_limit), at_limit);
    assert_eq!(
        short_base(&PathBuf::from("a".repeat(MAX_BASE + 1))),
        PathBuf::from("/tmp")
    );
}

#[test]
fn each_temp_dir_is_a_new_directory_of_its_own() {
    let a = TempDir::new("a");
    let b = TempDir::new("b");
    assert_ne!(a.path(), b.path());
    assert!(a.path().is_dir());
    assert!(b.path().is_dir());
    let prefix = format!("ccw-{}-", std::process::id());
    let name = a.path().file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with(&prefix), "unexpected name {name}");
}

#[test]
fn write_creates_missing_parents_and_returns_the_file() {
    let dir = TempDir::new("write");
    let file = dir.write("a/b/c.txt", "hello");
    assert_eq!(file, dir.path().join("a/b/c.txt"));
    assert_eq!(fs::read_to_string(&file).unwrap(), "hello");
}

#[test]
fn drop_removes_the_directory_and_its_files() {
    let dir = TempDir::new("drop");
    let path = dir.path().to_path_buf();
    dir.write("sub/f.txt", "x");
    drop(dir);
    assert!(!path.exists());
}
