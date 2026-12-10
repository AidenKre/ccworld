//! What `profile clear` deletes: the run files in the profile directory and nothing else.
//!
//! Must not know: what a run file holds, or how the person is asked.

use std::fs;
use std::path::{Path, PathBuf};

use super::files;

/// The run files a clear would delete.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Doomed {
    /// The files, oldest first.
    pub files: Vec<PathBuf>,
    /// Their sizes added up, in bytes.
    pub bytes: u64,
}

/// The files in `dir` that are named like run files and are regular files, with their size.
/// Anything else in the directory, a link or a directory named like a run included, is left.
pub fn doomed(dir: &Path) -> Doomed {
    let files = files::list(dir);
    let bytes = files
        .iter()
        .filter_map(|f| fs::metadata(f).ok())
        .map(|m| m.len())
        .sum();
    Doomed { files, bytes }
}

/// Deletes `doomed`; the number of files removed. One that cannot be removed is left.
pub fn remove(doomed: &Doomed) -> usize {
    doomed
        .files
        .iter()
        .filter(|f| fs::remove_file(f).is_ok())
        .count()
}

#[cfg(test)]
mod tests;
