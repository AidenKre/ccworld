//! Test helpers: `TempDir`, a scratch directory whose path is short enough to hold a unix
//! socket, and `watched`, a thread whose end a test waits for only up to a deadline.
//!
//! Must not know: any other module of this crate.

use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

static NEXT: AtomicU32 = AtomicU32::new(0);

/// Calls `ask` until it has an answer, for something that runs beside the test.
///
/// # Panics
///
/// If there is none after 10 seconds.
pub fn answered<T>(mut ask: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(answer) = ask() {
            return answer;
        }
        assert!(Instant::now() < end, "no answer in 10 s");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// How long a test waits for a thread or a peer of its own before it fails. Each of them
/// answers in milliseconds; the rest is room for a loaded runner.
pub const PATIENCE: Duration = Duration::from_secs(10);

/// A thread that sends back what its work returned, or the panic it ended in.
pub struct Watched<T> {
    done: mpsc::Receiver<std::thread::Result<T>>,
}

/// Runs `work` on a thread of its own. A test that waits on the thread with `Watched::finish`
/// fails at the deadline when the code under test never returns; a thread left spinning ends
/// with the test process.
pub fn watched<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Watched<T> {
    let (send, done) = mpsc::channel();
    std::thread::spawn(move || {
        // The test may have given up on the thread already; nobody is left to hear it.
        send.send(catch_unwind(AssertUnwindSafe(work))).ok();
    });
    Watched { done }
}

impl<T> Watched<T> {
    /// What the work returned.
    ///
    /// # Panics
    ///
    /// With the work's own panic if it ended in one, and if it has not ended within `limit`.
    pub fn finish(self, limit: Duration) -> T {
        match self.done.recv_timeout(limit) {
            Ok(Ok(value)) => value,
            Ok(Err(panic)) => resume_unwind(panic),
            Err(e) => panic!("no result within {limit:?}: {e}"),
        }
    }
}

/// A fresh directory under `std::env::temp_dir()`, removed with everything in it on drop.
/// It is named `ccw-<pid>-<n>`, so a socket path inside it stays under the 100-byte limit
/// for unix sockets.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    /// Creates a directory that no other `TempDir` alive at the same time shares.
    ///
    /// # Panics
    ///
    /// If the directory cannot be made; the message names `tag`.
    pub fn new(tag: &str) -> TempDir {
        TempDir::under(&std::env::temp_dir(), tag)
    }

    /// As [`TempDir::new`], with no `.git` in it or above it, for a test that expects to find
    /// no repository: under `/tmp` when `std::env::temp_dir()` lies inside one.
    ///
    /// # Panics
    ///
    /// If both lie inside a repository, or the directory cannot be made.
    pub fn outside_repositories(tag: &str) -> TempDir {
        let roots = [std::env::temp_dir(), PathBuf::from("/tmp")];
        let root = first_outside_repositories(&roots)
            .unwrap_or_else(|| panic!("TempDir for {tag}: a repository holds each of {roots:?}"));
        TempDir::under(root, tag)
    }

    fn under(root: &Path, tag: &str) -> TempDir {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = root.join(format!("ccw-{}-{n}", std::process::id()));
        // A directory of this name can only be left over from an earlier process with our pid.
        match fs::remove_dir_all(&path) {
            Ok(()) | Err(_) => {}
        }
        // Mode 0700, as a state directory must be, so a test can use the directory itself.
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap_or_else(|e| panic!("TempDir for {tag}: {e}"));
        TempDir { path }
    }

    /// A shell script of `body` at `rel` that its owner may run.
    ///
    /// # Panics
    ///
    /// If the file cannot be written or made executable.
    pub fn script(&self, rel: &str, body: &str) -> PathBuf {
        let file = self.write(rel, &format!("#!/bin/sh\n{body}\n"));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
        file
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
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .unwrap();
        }
        fs::write(&file, text).unwrap();
        file
    }
}

/// The text of `path`, read whole: tests may, the program may not (`tests/architecture.rs`).
pub fn read(path: impl AsRef<Path>) -> std::io::Result<String> {
    fs::read_to_string(path)
}

/// The bytes of `path`, read whole.
pub fn read_bytes(path: impl AsRef<Path>) -> std::io::Result<Vec<u8>> {
    fs::read(path)
}

/// A process id that existed and was reaped.
///
/// # Panics
///
/// If `true` cannot be run.
pub fn gone_pid() -> u32 {
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

/// The first of `roots` that has no `.git`, file or folder, in it or above it.
fn first_outside_repositories(roots: &[PathBuf]) -> Option<&Path> {
    roots
        .iter()
        .map(PathBuf::as_path)
        .find(|root| !root.ancestors().any(|a| a.join(".git").exists()))
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // Cleanup failing must not fail a test that already passed.
        match fs::remove_dir_all(&self.path) {
            Ok(()) | Err(_) => {}
        }
    }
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
fn a_root_inside_a_repository_is_passed_over() {
    let tmp = TempDir::outside_repositories("roots");
    // A checkout has a `.git` folder, a linked worktree a `.git` file.
    tmp.write("checkout/.git/HEAD", "");
    tmp.write("linked/.git", "");
    let below = tmp.write("checkout/target/tmp/f", "");
    let below = below.parent().unwrap().to_path_buf();
    let clean = tmp.path().join("clean");
    let roots = [below, tmp.path().join("linked"), clean.clone()];
    assert_eq!(first_outside_repositories(&roots), Some(clean.as_path()));
    assert_eq!(first_outside_repositories(&roots[..2]), None);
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

#[test]
fn a_watched_thread_hands_back_what_it_returned() {
    assert_eq!(watched(|| 7).finish(PATIENCE), 7);
}

#[test]
#[should_panic(expected = "the work failed")]
fn a_watched_thread_that_panics_fails_the_waiter_with_its_message() {
    watched(|| -> u8 { panic!("the work failed") }).finish(PATIENCE);
}

#[test]
#[should_panic(expected = "no result within")]
fn a_watched_thread_that_never_ends_fails_the_waiter_at_the_deadline() {
    let (hold, wait) = mpsc::channel::<()>();
    let stuck = watched(move || wait.recv().ok());
    // `hold` lives to the end of the test, so the thread stays blocked past the deadline.
    let _hold = hold;
    stuck.finish(Duration::from_millis(50));
}
