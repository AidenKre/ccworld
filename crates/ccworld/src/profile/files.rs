//! The run files: one per run, named by start time, private to the owner, pruned to the newest
//! few, and held under a size cap by thinning their oldest samples.
//!
//! Must not know: what the lines say, beyond which of the three kinds each one is.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use crate::sys;

/// Run files kept, this run's included.
pub const KEEP_RUNS: usize = 50;
/// The most bytes a run file holds.
pub const MAX_FILE_BYTES: u64 = 4 << 20;
/// How many following seconds a start is moved on when a file of its name exists.
const NAME_TRIES: u64 = 100;
/// The newest lines thinning leaves alone while there are older ones to take; in a short file
/// a quarter of its lines.
const RECENT_LINES: usize = 300;
/// What a sample line begins with.
const SAMPLE: &str = r#"{"kind":"sample""#;
/// What a summary line begins with.
const SUMMARY: &str = r#"{"kind":"summary""#;
/// Thinning stops below this share of the cap (in quarters), so the next lines do not thin
/// again at once.
const THIN_TO_QUARTERS: u64 = 3;

/// The name of the file for a run that began at `start_s`: fixed-width, so name order is time
/// order.
pub fn file_name(start_s: u64) -> String {
    format!("run-{start_s:010}.jsonl")
}

/// Whether `name` is one of ours, so nothing else in the directory is ever read or removed.
fn is_run_name(name: &str) -> bool {
    name.strip_prefix("run-")
        .and_then(|rest| rest.strip_suffix(".jsonl"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The run files in `dir`, oldest first: regular files named like ours, so a directory or a
/// link with such a name is neither read nor removed. A directory that cannot be read has none.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_str().is_some_and(is_run_name))
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .collect();
    files.sort();
    files
}

/// Removes the oldest run files in `dir` until at most `keep` are left; `own` is never one of
/// them.
fn prune(dir: &Path, keep: usize, own: &Path) {
    let files = list(dir);
    let excess = files.len().saturating_sub(keep);
    for old in files.iter().filter(|f| f.as_path() != own).take(excess) {
        // A file that cannot be removed is left; the next run tries again.
        fs::remove_file(old).ok();
    }
}

/// The file of the run in progress.
pub struct RunFile {
    /// Where it is.
    path: PathBuf,
    /// Open for appending.
    file: File,
    /// Bytes in it.
    size: u64,
    /// The most bytes it may hold.
    max_bytes: u64,
    /// The first line, which thinning always keeps.
    header: String,
}

impl RunFile {
    /// Makes the file of a run that began at `start_s` in `dir`, which must exist, with `header`
    /// as its first line, and removes files beyond the newest `keep`. A file of that name
    /// already there is never opened: the start moves on a second, as often as it takes.
    pub fn create(
        dir: &Path,
        start_s: u64,
        header: &str,
        max_bytes: u64,
        keep: usize,
    ) -> io::Result<RunFile> {
        let mut tries = 0;
        let (path, file) = loop {
            let path = dir.join(file_name(start_s.saturating_add(tries)));
            match OpenOptions::new()
                .create_new(true)
                .append(true)
                .mode(0o600)
                .open(&path)
            {
                Ok(file) => break (path, file),
                Err(e) if e.kind() == ErrorKind::AlreadyExists && tries < NAME_TRIES => {
                    tries += 1;
                }
                Err(e) => return Err(e),
            }
        };
        prune(dir, keep.max(1), &path);
        let mut run = RunFile {
            path,
            file,
            size: 0,
            max_bytes,
            header: header.to_string(),
        };
        run.write(header)?;
        Ok(run)
    }

    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Bytes in the file.
    #[cfg(test)]
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Appends `line` and a newline, in one write, so a run killed between lines leaves whole
    /// ones. A line that would take the file past its cap thins the file first.
    pub fn append(&mut self, line: &str) -> io::Result<()> {
        let need = line.len() as u64 + 1;
        if self.size.saturating_add(need) > self.max_bytes {
            let room = self.max_bytes.saturating_sub(need);
            self.thin(room.min(self.max_bytes / 4 * THIN_TO_QUARTERS))?;
        }
        self.write(line)
    }

    /// Writes one line at the end.
    fn write(&mut self, line: &str) -> io::Result<()> {
        let mut bytes = Vec::with_capacity(line.len() + 1);
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
        self.file.write_all(&bytes)?;
        self.size += bytes.len() as u64;
        Ok(())
    }

    /// Rewrites the file with its oldest samples dropped until it holds at most `target`
    /// bytes, and goes on appending to the new one. A file that cannot be read back is started
    /// over from its first line.
    fn thin(&mut self, target: u64) -> io::Result<()> {
        let read = sys::read_capped(&self.path, self.max_bytes.saturating_mul(2));
        let target = usize::try_from(target).unwrap_or(usize::MAX);
        let text = match read {
            Ok(Some(text)) => thinned(&text, target),
            Ok(None) | Err(_) => format!("{}\n", self.header),
        };
        sys::write_atomic_unsynced(&self.path, text.as_bytes(), 0o600)?;
        self.file = OpenOptions::new().append(true).open(&self.path)?;
        self.size = text.len() as u64;
        Ok(())
    }
}

/// `text` with lines left out until it is at most `target` bytes: the first line and the last
/// summary stay, and the newest [`RECENT_LINES`] go last. Samples go first, every second one
/// starting with the oldest, then summaries the same way, then whatever else is oldest.
fn thinned(text: &str, target: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut keep = vec![true; lines.len()];
    let size = |keep: &[bool]| -> usize {
        lines
            .iter()
            .zip(keep)
            .filter(|(_, k)| **k)
            .map(|(l, _)| l.len() + 1)
            .sum()
    };
    let last_summary = lines.iter().rposition(|l| l.starts_with(SUMMARY));
    let recent_from = lines.len() - RECENT_LINES.min(lines.len() / 4);
    for kind in [SAMPLE, SUMMARY] {
        while size(&keep) > target {
            let eligible: Vec<usize> = (1..recent_from)
                .filter(|&i| keep[i] && Some(i) != last_summary)
                .filter(|&i| lines[i].starts_with(kind))
                .collect();
            let gone: Vec<usize> = match eligible.len() {
                0 | 1 => eligible,
                _ => eligible.into_iter().step_by(2).collect(),
            };
            if gone.is_empty() {
                break;
            }
            for i in gone {
                keep[i] = false;
            }
        }
    }
    for i in 1..lines.len() {
        if size(&keep) <= target {
            break;
        }
        if Some(i) != last_summary {
            keep[i] = false;
        }
    }
    let mut out = String::new();
    for (line, _) in lines.iter().zip(&keep).filter(|(_, k)| **k) {
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests;
