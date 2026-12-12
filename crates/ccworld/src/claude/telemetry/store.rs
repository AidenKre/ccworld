//! The file `<state>/telemetry/api_requests.jsonl`: opened private, appended to one batch at a
//! time, and told which requests it already holds for this run.
//!
//! Must not know: where the lines come from, HTTP, or how anyone reads the file later.

use super::otlp::Record;
use crate::sys::ensure_private_dir;
use std::collections::{HashSet, VecDeque};
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// The file's name inside the telemetry directory.
pub const FILE: &str = "api_requests.jsonl";

/// How many request ids a run remembers. The oldest is forgotten first, so a collector left
/// running for weeks keeps a bounded set; a repeat that late is not expected.
const REMEMBERED: usize = 100_000;

/// The open file and the request ids written since this run began.
pub struct Store {
    /// The file, open for appending.
    file: File,
    /// The request ids written, for a quick answer.
    seen: HashSet<String>,
    /// The same ids, oldest first.
    order: VecDeque<String>,
    /// The most ids kept in `seen`.
    capacity: usize,
}

impl Store {
    /// Makes `dir` (and its parents) private to `uid` with mode 0700 and opens the file in it
    /// for appending, mode 0600, made so if it was wider. Fails when `dir` is not safe to use
    /// (see `ensure_private_dir`) or when the path of the file is a link or a directory.
    pub fn open(dir: &Path, uid: u32) -> io::Result<Store> {
        ensure_private_dir(dir, uid)?;
        let path = dir.join(FILE);
        if let Ok(meta) = fs::symlink_metadata(&path)
            && !meta.file_type().is_file()
        {
            let message = format!("{} is not a regular file", path.display());
            return Err(io::Error::new(ErrorKind::InvalidInput, message));
        }
        let file = OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&path)?;
        // The umask may have narrowed the mode given at creation, and an older file may be wider.
        file.set_permissions(Permissions::from_mode(0o600))?;
        Ok(Store {
            file,
            seen: HashSet::new(),
            order: VecDeque::new(),
            capacity: REMEMBERED,
        })
    }

    /// Appends the records whose request id has not been written in this run, and none twice
    /// from the same batch, in one write. Records without a request id are always written.
    /// Returns how many lines were written. A failed write remembers nothing.
    pub fn append(&mut self, records: Vec<Record>) -> io::Result<usize> {
        let mut batch = String::new();
        let mut ids = Vec::new();
        let mut in_batch = HashSet::new();
        let mut lines = 0;
        for record in records {
            if let Some(id) = record.request_id {
                if self.seen.contains(&id) || !in_batch.insert(id.clone()) {
                    continue;
                }
                ids.push(id);
            }
            batch.push_str(&record.line);
            batch.push('\n');
            lines += 1;
        }
        if lines == 0 {
            return Ok(0);
        }
        self.put(batch.as_bytes(), Write::write_all)?;
        for id in ids {
            self.remember(id);
        }
        Ok(lines)
    }

    /// Writes `bytes` with `write`. A write that fails is cut back to where the file ended
    /// before it, so a failure leaves no half line for the next batch to follow.
    fn put(
        &mut self,
        bytes: &[u8],
        write: impl FnOnce(&mut File, &[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        let before = self.file.metadata()?.len();
        let written = write(&mut self.file, bytes);
        if written.is_err() {
            // The write's own error is the one worth reporting.
            self.file.set_len(before).ok();
        }
        written
    }

    /// Notes `id` as written, forgetting the oldest id past the capacity.
    fn remember(&mut self, id: String) {
        self.order.push_back(id.clone());
        self.seen.insert(id);
        if self.order.len() > self.capacity
            && let Some(oldest) = self.order.pop_front()
        {
            self.seen.remove(&oldest);
        }
    }

    /// The same store whose file cannot be written to: a handle on it opened for reading.
    #[cfg(test)]
    pub(super) fn unwritable(mut self, path: &Path) -> Store {
        self.file = File::open(path).unwrap();
        self
    }

    /// The same store forgetting ids sooner, so a test need not write 100,000 of them.
    #[cfg(test)]
    fn with_capacity(mut self, capacity: usize) -> Store {
        self.capacity = capacity;
        self
    }
}

#[cfg(test)]
mod tests;
