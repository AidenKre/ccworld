//! The log files: size-capped, numbered in order, and pruned to the newest few.
//!
//! Must not know: what the lines say.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// The file with this start time and number: fixed-width, so name order is time order.
pub fn file_name(started_s: u64, number: u32) -> String {
    format!("ccworld-{started_s:010}-{number:06}.jsonl")
}

/// Whether `name` is one of ours, so nothing else in the directory is ever read or removed.
fn is_log_name(name: &str) -> bool {
    let middle = name
        .strip_prefix("ccworld-")
        .and_then(|rest| rest.strip_suffix(".jsonl"));
    middle.is_some_and(|m| {
        m.split_once('-').is_some_and(|(start, number)| {
            [start, number]
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        })
    })
}

/// The log files in `dir`, oldest first: regular files named like ours, so a directory or a
/// link with such a name is neither read nor removed. A directory that cannot be read has none.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_str().is_some_and(is_log_name))
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .collect();
    files.sort();
    files
}

/// Removes the oldest log files in `dir` until at most `keep` are left.
fn prune(dir: &Path, keep: usize) {
    let files = list(dir);
    for old in files.iter().take(files.len().saturating_sub(keep)) {
        // A file that cannot be removed is left; the next rotation tries again.
        fs::remove_file(old).ok();
    }
}

/// Opens `path` for appending, private to the owner; returns it with its size.
fn open_private(path: &Path) -> io::Result<(File, u64)> {
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    let size = file.metadata()?.len();
    Ok((file, size))
}

/// The file being written and the rules for starting the next one.
pub struct Rotating {
    /// Where the files are.
    dir: PathBuf,
    /// The start time in the names of this run's files.
    started_s: u64,
    /// The number of the file being written.
    number: u32,
    /// The file being written.
    out: BufWriter<File>,
    /// Bytes in it, buffered ones included.
    written: u64,
    /// The most bytes a file may hold.
    max_bytes: u64,
    /// How many files are kept, this one included.
    keep: usize,
}

impl Rotating {
    /// Opens the first file of a run in `dir` (which must exist) and removes files beyond the
    /// newest `keep`, earlier runs' included.
    pub fn open(dir: &Path, started_s: u64, max_bytes: u64, keep: usize) -> io::Result<Rotating> {
        let (file, written) = open_private(&dir.join(file_name(started_s, 0)))?;
        let keep = keep.max(1);
        prune(dir, keep);
        Ok(Rotating {
            dir: dir.to_path_buf(),
            started_s,
            number: 0,
            out: BufWriter::new(file),
            written,
            max_bytes,
            keep,
        })
    }

    /// Appends `line` and a newline. A line that would take the file past its cap goes to a
    /// new file instead, unless this one is still empty.
    pub fn write_line(&mut self, line: &str) -> io::Result<()> {
        let size = u64::try_from(line.len())
            .unwrap_or(u64::MAX)
            .saturating_add(1);
        if self.written > 0 && self.written.saturating_add(size) > self.max_bytes {
            self.rotate()?;
        }
        self.out.write_all(line.as_bytes())?;
        self.out.write_all(b"\n")?;
        self.written = self.written.saturating_add(size);
        Ok(())
    }

    /// Pushes buffered lines to the file.
    pub fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }

    /// Finishes this file and starts the next, then prunes.
    fn rotate(&mut self) -> io::Result<()> {
        self.out.flush()?;
        self.number += 1;
        let (file, written) = open_private(&self.dir.join(file_name(self.started_s, self.number)))?;
        self.out = BufWriter::new(file);
        self.written = written;
        prune(&self.dir, self.keep);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use std::os::unix::fs::PermissionsExt;

    fn names(dir: &Path) -> Vec<String> {
        list(dir)
            .iter()
            .filter_map(|p| p.file_name()?.to_str().map(str::to_string))
            .collect()
    }

    #[test]
    fn names_sort_in_time_order_and_only_ours_are_listed() {
        assert_eq!(
            file_name(1_700_000_000, 3),
            "ccworld-1700000000-000003.jsonl"
        );
        let dir = TempDir::new("files-list");
        for name in [
            "ccworld-1700000000-000001.jsonl",
            "ccworld-1700000000-000000.jsonl",
            "ccworld-1600000000-000007.jsonl",
            "notes.txt",
            "ccworld-17x-000000.jsonl",
            "ccworld-1700000000.jsonl",
            "ccworld--000000.jsonl",
            "ccworld-1700000000-.jsonl",
        ] {
            fs::write(dir.path().join(name), "").unwrap();
        }
        assert_eq!(
            names(dir.path()),
            [
                "ccworld-1600000000-000007.jsonl",
                "ccworld-1700000000-000000.jsonl",
                "ccworld-1700000000-000001.jsonl",
            ]
        );
        assert_eq!(names(&dir.path().join("missing")), Vec::<String>::new());
    }

    #[test]
    fn only_regular_files_are_counted_or_removed() {
        use std::os::unix::fs::symlink;
        let dir = TempDir::new("files-regular");
        let old = file_name(10, 0);
        fs::create_dir(dir.path().join(&old)).unwrap();
        fs::write(dir.path().join("elsewhere.txt"), "mine").unwrap();
        let link = file_name(20, 0);
        symlink(dir.path().join("elsewhere.txt"), dir.path().join(&link)).unwrap();
        for start in [100, 200, 300] {
            fs::write(dir.path().join(file_name(start, 0)), "").unwrap();
        }
        Rotating::open(dir.path(), 400, 10, 3).unwrap();
        assert_eq!(
            names(dir.path()),
            [file_name(200, 0), file_name(300, 0), file_name(400, 0)]
        );
        assert!(dir.path().join(&old).is_dir());
        assert!(dir.path().join(&link).is_symlink());
        assert_eq!(
            fs::read_to_string(dir.path().join("elsewhere.txt")).unwrap(),
            "mine"
        );
    }

    #[test]
    fn a_full_file_gives_way_to_the_next_and_none_passes_the_cap() {
        let dir = TempDir::new("files-cap");
        let mut files = Rotating::open(dir.path(), 100, 30, 100).unwrap();
        for i in 0..10 {
            files.write_line(&format!("line-number-{i}")).unwrap();
        }
        files.flush().unwrap();
        let all = list(dir.path());
        assert_eq!(all.len(), 5);
        let mut text = String::new();
        for path in &all {
            let body = fs::read_to_string(path).unwrap();
            assert!(body.len() <= 30, "{path:?} holds {} bytes", body.len());
            text.push_str(&body);
        }
        let want = (0..10).fold(String::new(), |all, i| all + &format!("line-number-{i}\n"));
        assert_eq!(text, want);
    }

    #[test]
    fn a_line_exactly_filling_the_cap_stays_and_one_more_byte_rotates() {
        let dir = TempDir::new("files-edge");
        let mut files = Rotating::open(dir.path(), 100, 10, 100).unwrap();
        files.write_line("123456789").unwrap();
        assert_eq!(list(dir.path()).len(), 1);
        files.write_line("a").unwrap();
        assert_eq!(list(dir.path()).len(), 2);
        let mut alone = Rotating::open(dir.path(), 200, 4, 100).unwrap();
        alone.write_line("far too long for the cap").unwrap();
        alone.flush().unwrap();
        assert_eq!(list(dir.path()).len(), 3);
    }

    #[test]
    fn only_the_newest_files_are_kept_across_runs() {
        let dir = TempDir::new("files-keep");
        for start in [100, 200, 300] {
            let mut files = Rotating::open(dir.path(), start, 10, 4).unwrap();
            for _ in 0..3 {
                files.write_line("0123456789").unwrap();
            }
            files.flush().unwrap();
        }
        let left = names(dir.path());
        assert_eq!(left.len(), 4);
        assert_eq!(
            left.last().map(String::as_str),
            Some("ccworld-0000000300-000002.jsonl")
        );
        assert_eq!(
            left.first().map(String::as_str),
            Some("ccworld-0000000200-000002.jsonl")
        );
    }

    #[test]
    fn a_restart_in_the_same_second_appends_and_counts_what_is_there() {
        let dir = TempDir::new("files-again");
        let mut first = Rotating::open(dir.path(), 100, 20, 5).unwrap();
        first.write_line("0123456789").unwrap();
        first.flush().unwrap();
        let mut second = Rotating::open(dir.path(), 100, 20, 5).unwrap();
        second.write_line("0123456789").unwrap();
        second.flush().unwrap();
        assert_eq!(list(dir.path()).len(), 2);
        let path = dir.path().join(file_name(100, 0));
        assert_eq!(fs::read_to_string(path).unwrap(), "0123456789\n");
    }

    #[test]
    fn files_are_private_to_the_owner() {
        let dir = TempDir::new("files-mode");
        Rotating::open(dir.path(), 100, 10, 5).unwrap();
        let path = dir.path().join(file_name(100, 0));
        let mode = fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
