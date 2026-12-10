//! The run files: one per run, named by start time, private to the owner, pruned to the newest
//! few, and held under a size cap by thinning their oldest samples.
//!
//! Must not know: what the lines say, beyond which of the three kinds each one is.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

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
/// The longest line thinning reads; a file with a longer one is not ours and is started over.
const MAX_LINE: usize = 64 * 1024;
/// Appends dropped after a failed thinning before it is tried again, so a disk that cannot be
/// written does not make every line read the file.
const THIN_RETRY_APPENDS: u32 = 60;
/// A temp file of an interrupted rewrite is removed once it is this old.
const STALE_TMP: Duration = Duration::from_secs(3600);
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

/// Removes the temp files an interrupted rewrite left in `dir`: regular files named
/// `run-*.tmp` and not touched for [`STALE_TMP`], so one being written now is left alone.
fn remove_stale_tmp(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let ours = name.to_str().is_some_and(|n| {
            n.starts_with("run-") && Path::new(n).extension().is_some_and(|e| e == "tmp")
        });
        let old = entry
            .metadata()
            .ok()
            .filter(fs::Metadata::is_file)
            .and_then(|m| m.modified().ok())
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age >= STALE_TMP);
        if ours && old {
            fs::remove_file(entry.path()).ok();
        }
    }
}

/// What thinning knows of one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A sample.
    Sample,
    /// A summary.
    Summary,
    /// Anything else, the first line included.
    Other,
}

/// One line as thinning sees it: its kind and its length without the newline.
#[derive(Clone, Copy, Debug)]
struct Meta {
    /// What it is.
    kind: Kind,
    /// Bytes, newline not counted.
    len: usize,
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
    /// Set when the file cannot be written any more: later lines are dropped.
    broken: bool,
    /// Appends still to drop before thinning is tried again after it failed.
    thin_wait: u32,
    /// Lines that were not written.
    dropped: u64,
    /// The most bytes thinning has held at once, an estimate.
    thin_peak: usize,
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
        remove_stale_tmp(dir);
        let mut run = RunFile {
            path,
            file,
            size: 0,
            max_bytes,
            header: header.to_string(),
            broken: false,
            thin_wait: 0,
            dropped: 0,
            thin_peak: 0,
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

    /// Lines that could not be written: the file is full and could not be thinned, or could not
    /// be written any more.
    #[cfg(test)]
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// The most bytes thinning has held at once, as an estimate; 0 before the first thinning.
    pub fn thin_peak_bytes(&self) -> usize {
        self.thin_peak
    }

    /// Bytes the file's own state may have taken from the process: the first line it keeps and
    /// the high-water mark of thinning, which the allocator may not give back.
    pub fn held_bytes(&self) -> usize {
        self.header.capacity() + self.thin_peak_bytes()
    }

    /// Appends `line` and a newline, in one write, so a run killed between lines leaves whole
    /// ones. A line that would take the file past its cap thins the file first. When thinning
    /// fails the line and the next 60 appends (`THIN_RETRY_APPENDS`) over the cap are dropped and counted
    /// before it is tried again; a file that cannot be written any more drops every line.
    pub fn append(&mut self, line: &str) -> io::Result<()> {
        if self.broken {
            return self.drop_line();
        }
        let need = line.len() as u64 + 1;
        if self.size.saturating_add(need) > self.max_bytes {
            if self.thin_wait > 0 {
                self.thin_wait -= 1;
                return self.drop_line();
            }
            let room = self.max_bytes.saturating_sub(need);
            if let Err(e) = self.thin(room.min(self.max_bytes / 4 * THIN_TO_QUARTERS)) {
                self.thin_wait = THIN_RETRY_APPENDS;
                self.dropped += 1;
                return Err(e);
            }
        }
        self.write(line)
    }

    /// Counts a line that is not written.
    fn drop_line(&mut self) -> io::Result<()> {
        self.dropped += 1;
        Err(io::Error::other("the run file cannot take more lines"))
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
    /// bytes, and goes on appending to the new one. The file is read twice a line at a time,
    /// once to know what each line is and once to copy the ones kept into a temp file beside
    /// it, so memory holds a few bytes a line, never the file. A file that cannot be read back
    /// is started over from its first line.
    fn thin(&mut self, target: u64) -> io::Result<()> {
        let target = usize::try_from(target).unwrap_or(usize::MAX);
        let name = file_name_of(&self.path);
        let tmp = self.path.with_file_name(format!("{name}.thin.tmp"));
        let kept = if let Ok(metas) = survey(&self.path) {
            let keep = plan(&metas, target);
            let held = metas.capacity() * std::mem::size_of::<Meta>() + keep.len();
            self.thin_peak = self.thin_peak.max(held + 2 * 8192 + MAX_LINE);
            let kept = copy_kept(&self.path, &tmp, &keep, &metas).inspect_err(|_| {
                fs::remove_file(&tmp).ok();
            })?;
            fs::rename(&tmp, &self.path).inspect_err(|_| {
                fs::remove_file(&tmp).ok();
            })?;
            kept
        } else {
            let text = format!("{}\n", self.header);
            sys::write_atomic_unsynced(&self.path, text.as_bytes(), 0o600)?;
            text.len() as u64
        };
        match OpenOptions::new().append(true).open(&self.path) {
            Ok(file) => self.file = file,
            Err(e) => {
                // The old handle points at a file that is gone from the directory.
                self.broken = true;
                return Err(e);
            }
        }
        self.size = kept;
        Ok(())
    }
}

/// The file name of `path`.
fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// What each line of the file at `path` is, in order. A line over [`MAX_LINE`] is an error.
fn survey(path: &Path) -> io::Result<Vec<Meta>> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut buf = Vec::new();
    let mut metas = Vec::new();
    loop {
        buf.clear();
        let limit = MAX_LINE as u64 + 1;
        let n = reader.by_ref().take(limit).read_until(b'\n', &mut buf)?;
        if n == 0 {
            return Ok(metas);
        }
        if buf.len() > MAX_LINE {
            return Err(ErrorKind::InvalidData.into());
        }
        if buf.last() == Some(&b'\n') {
            buf.pop();
        }
        let kind = if buf.starts_with(SAMPLE.as_bytes()) {
            Kind::Sample
        } else if buf.starts_with(SUMMARY.as_bytes()) {
            Kind::Summary
        } else {
            Kind::Other
        };
        metas.push(Meta {
            kind,
            len: buf.len(),
        });
    }
}

/// Copies the lines of `from` that `keep` says to keep into a new file `to`, private to the
/// owner, and returns the bytes written.
fn copy_kept(from: &Path, to: &Path, keep: &[bool], metas: &[Meta]) -> io::Result<u64> {
    fs::remove_file(to).ok();
    let out = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(to)?;
    let mut out = BufWriter::new(out);
    let mut reader = BufReader::new(File::open(from)?);
    let mut buf = Vec::new();
    let mut written = 0u64;
    for (wanted, meta) in keep.iter().zip(metas) {
        buf.clear();
        let limit = MAX_LINE as u64 + 1;
        reader.by_ref().take(limit).read_until(b'\n', &mut buf)?;
        if *wanted {
            if buf.last() != Some(&b'\n') {
                buf.push(b'\n');
            }
            out.write_all(&buf)?;
            written += meta.len as u64 + 1;
        }
    }
    out.flush()?;
    Ok(written)
}

/// Which lines to keep, so that what is kept is at most `target` bytes: the first line and the
/// last summary stay, and the newest [`RECENT_LINES`] go last. Samples go first, every second
/// one starting with the oldest, then summaries the same way, then whatever else is oldest.
fn plan(lines: &[Meta], target: usize) -> Vec<bool> {
    let mut keep = vec![true; lines.len()];
    let size = |keep: &[bool]| -> usize {
        lines
            .iter()
            .zip(keep)
            .filter(|(_, k)| **k)
            .map(|(l, _)| l.len + 1)
            .sum()
    };
    let last_summary = lines.iter().rposition(|l| l.kind == Kind::Summary);
    let recent_from = lines.len() - RECENT_LINES.min(lines.len() / 4);
    for kind in [Kind::Sample, Kind::Summary] {
        while size(&keep) > target {
            let eligible: Vec<usize> = (1..recent_from)
                .filter(|&i| keep[i] && Some(i) != last_summary)
                .filter(|&i| lines[i].kind == kind)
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
    keep
}

/// `text` thinned as [`plan`] says.
#[cfg(test)]
fn thinned(text: &str, target: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let kind = |l: &str| {
        if l.starts_with(SAMPLE) {
            Kind::Sample
        } else if l.starts_with(SUMMARY) {
            Kind::Summary
        } else {
            Kind::Other
        }
    };
    let metas: Vec<Meta> = lines
        .iter()
        .map(|l| Meta {
            kind: kind(l),
            len: l.len(),
        })
        .collect();
    let keep = plan(&metas, target);
    let mut out = String::new();
    for (line, _) in lines.iter().zip(&keep).filter(|(_, k)| **k) {
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests;
