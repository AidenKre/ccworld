//! A directory of a test's own, for the integration tests to include. It must not know what a
//! test puts in it.

use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// A fresh directory under the system's temp directory, removed with everything in it on
/// drop.
pub struct Scratch(PathBuf);

impl Scratch {
    /// Makes a directory that no other `Scratch` alive shares, named after `tag`, with mode
    /// 0700 whatever the umask, as a state directory's ancestor check needs.
    pub fn new(tag: &str) -> io::Result<Scratch> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("ccw-{tag}-{}-{n}", std::process::id()));
        // A directory of this name is left over from an earlier process with our pid.
        fs::remove_dir_all(&dir).ok();
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        Ok(Scratch(dir))
    }

    /// The directory.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // Cleanup failing must not fail a test that already passed.
        fs::remove_dir_all(&self.0).ok();
    }
}
