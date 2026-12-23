//! Reads the tail of a JSON Lines file.
//!
//! Must not know: Claude Code's file formats.

use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::sys::open_regular;

/// The longest line kept, in bytes without the newline; a longer one is dropped.
pub const MAX_LINE: usize = 4 * 1024 * 1024;
/// The most bytes of a file held at once while it is read.
const CHUNK: usize = 64 * 1024;

/// A reader that follows an append-only file by a saved offset.
pub struct Tail {
    path: PathBuf,
    rotated: Option<PathBuf>,
    offset: u64,
    ino: Option<u64>,
    partial: Vec<u8>,
    skipping: bool,
    gone: bool,
    first: Option<u64>,
    /// The inode and offset the first read is to resume at.
    saved: Option<(u64, u64)>,
    lines: u64,
    /// Whether any read has got to its end.
    read: bool,
}

impl Tail {
    /// Follows `path` from its first byte.
    pub fn new(path: PathBuf) -> Tail {
        Tail {
            path,
            rotated: None,
            offset: 0,
            ino: None,
            partial: Vec::new(),
            skipping: false,
            gone: false,
            first: None,
            saved: None,
            lines: 0,
            read: false,
        }
    }

    /// Follows `path` but starts the first read `window` bytes before the end, dropping the
    /// line that start falls inside.
    pub fn from_end(path: PathBuf, window: u64) -> Tail {
        Tail {
            first: Some(window),
            ..Tail::new(path)
        }
    }

    #[must_use]
    /// Names the file the old one is renamed to on rotation, so its unread end is drained.
    pub fn rotated_to(self, rotated: PathBuf) -> Tail {
        Tail {
            rotated: Some(rotated),
            ..self
        }
    }

    /// Follows `path` from `offset`, a [`Tail::committed_offset`] saved earlier, if the file
    /// found there by the first read still has inode `ino` and is at least `offset` long,
    /// else from its first byte. An offset inside a line drops the rest of that line.
    pub fn resume(path: PathBuf, ino: u64, offset: u64) -> Tail {
        Tail {
            offset,
            saved: Some((ino, offset)),
            ..Tail::new(path)
        }
    }

    /// The inode of the file last read; `None` before the first read.
    pub fn ino(&self) -> Option<u64> {
        self.ino
    }

    /// Whether a read has got through without an error. Until then the lines still to come
    /// may have been in the file before it was followed.
    pub fn has_read(&self) -> bool {
        self.read
    }

    /// The offset to save for [`Tail::resume`]: that of [`Tail::offset`] less the unfinished
    /// line held back, which a resumed tail must read again. A line past [`MAX_LINE`] is not
    /// held, so the offset moves on through it.
    pub fn committed_offset(&self) -> u64 {
        self.offset - self.partial.len() as u64
    }

    /// The file followed.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// How many lines this tail has handed out since it began reading the current file, which
    /// is its start or, for a tail begun with [`Tail::from_end`], the line after the window's
    /// first. It is a place in what ccworld read, not always a line number of the file.
    pub fn lines_read(&self) -> u64 {
        self.lines
    }

    /// The offset in the current file up to which bytes were consumed.
    pub fn offset(&self) -> u64 {
        self.offset
    }

    /// Whether a regular file is at the path now.
    pub fn exists(&self) -> bool {
        fs::metadata(&self.path).is_ok_and(|m| m.is_file())
    }

    /// The lines [`Tail::each_line`] hands over, collected, for the tests.
    #[cfg(test)]
    pub fn read_lines(&mut self, max_bytes: u64) -> io::Result<Vec<String>> {
        let mut lines = Vec::new();
        self.each_line(max_bytes, &mut |_, line| lines.push(line.to_owned()))?;
        Ok(lines)
    }

    /// Reads at most `max_bytes` of new bytes and returns the lines they complete: no `\n`, no
    /// trailing CR, invalid UTF-8 replaced. A missing file or a non-file gives no lines.
    /// A file whose inode and length are those already read to the end is not opened: a look
    /// is one system call where a read takes six, and most polls find nothing new.
    /// Each line is handed to `each` with its number in the file, counted from 1, as soon as
    /// it is read: no more than 64 KiB of the file and one unfinished line are held, so a
    /// long replay costs no more memory than a short one. Lines handed over stay read if a
    /// later part of the file fails.
    pub fn each_line(&mut self, max_bytes: u64, each: &mut dyn FnMut(u64, &str)) -> io::Result<()> {
        if let Ok(meta) = fs::metadata(&self.path)
            && !self.gone
            && self.ino == Some(meta.ino())
            && meta.len() == self.offset
        {
            return Ok(());
        }
        let Some(mut file) = open_regular(&self.path)? else {
            self.gone = self.ino.is_some();
            return Ok(());
        };
        let meta = file.metadata()?;
        let mut budget = max_bytes;
        match self.ino {
            None => self.start(meta.ino(), meta.len()),
            // A path that vanished and came back is a new file even when Linux reuses the inode.
            Some(old) if self.gone || old != meta.ino() => {
                // The unread end of the old file sits under the rotated name.
                if let Some((mut old_file, old_len)) = self.rotated_old(old)? {
                    let read = self.pump(&mut old_file, budget, each)?;
                    budget = budget.saturating_sub(read);
                    if self.offset < old_len {
                        return Ok(());
                    }
                }
                self.reset(meta.ino());
            }
            Some(_) if meta.len() < self.offset => self.reset(meta.ino()),
            Some(_) => {}
        }
        self.pump(&mut file, budget, each)?;
        Ok(())
    }

    /// The rotated file, when it is the file this tail was reading.
    fn rotated_old(&self, old: u64) -> io::Result<Option<(File, u64)>> {
        let Some(path) = &self.rotated else {
            return Ok(None);
        };
        let Some(file) = open_regular(path)? else {
            return Ok(None);
        };
        let meta = file.metadata()?;
        Ok((meta.ino() == old).then_some((file, meta.len())))
    }

    /// Forgets the old file and begins the one with inode `ino` at its start.
    fn reset(&mut self, ino: u64) {
        self.ino = Some(ino);
        self.offset = 0;
        self.partial.clear();
        self.skipping = false;
        self.gone = false;
        self.lines = 0;
    }

    /// Sets up the first read of the file with inode `ino`, `len` bytes long.
    fn start(&mut self, ino: u64, len: u64) {
        self.reset(ino);
        let start = match (self.saved, self.first) {
            (Some((was, at)), _) if was == ino && at <= len => at,
            (None, Some(window)) => len.saturating_sub(window),
            _ => 0,
        };
        if start > 0 {
            // Begin one byte early so a start exactly on a line boundary keeps that line.
            self.offset = start - 1;
            self.skipping = true;
        }
    }

    /// Reads up to `budget` bytes at the offset, hands each finished line to `each` with its
    /// number and returns how many bytes were read.
    fn pump<F: Read + Seek>(
        &mut self,
        file: &mut F,
        budget: u64,
        each: &mut dyn FnMut(u64, &str),
    ) -> io::Result<u64> {
        file.seek(SeekFrom::Start(self.offset))?;
        let mut chunks = BufReader::with_capacity(CHUNK, file.take(budget));
        let mut read = 0;
        loop {
            let chunk = match chunks.fill_buf() {
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                chunk => chunk?,
            };
            let len = chunk.len();
            if len == 0 {
                self.read = true;
                return Ok(read);
            }
            for segment in chunk.split_inclusive(|&b| b == b'\n') {
                self.segment(segment, each);
            }
            self.offset += len as u64;
            read += len as u64;
            chunks.consume(len);
        }
    }

    /// Takes the next piece of the file: a line's end, with its newline, or the part of a line
    /// a chunk stops in.
    fn segment(&mut self, segment: &[u8], each: &mut dyn FnMut(u64, &str)) {
        let (body, done) = match segment.split_last() {
            Some((b'\n', body)) => (body, true),
            _ => (segment, false),
        };
        if self.skipping {
            self.skipping = !done;
        } else if self.partial.len() + body.len() > MAX_LINE {
            self.partial = Vec::new();
            self.skipping = !done;
        } else if !done {
            self.partial.extend_from_slice(body);
        } else {
            self.lines += 1;
            // A line whole in one chunk is handed over where it lies, without a copy.
            if self.partial.is_empty() {
                each(self.lines, &text(body));
            } else {
                let mut line = std::mem::take(&mut self.partial);
                line.extend_from_slice(body);
                each(self.lines, &text(&line));
            }
        }
    }
}

/// The text of `line` without a carriage return at its end.
fn text(line: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(line.strip_suffix(b"\r").unwrap_or(line))
}

pub(crate) mod trace;

#[cfg(test)]
mod tests;
