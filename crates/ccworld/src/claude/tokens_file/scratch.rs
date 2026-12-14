//! The room outside memory the reply ids go to: a file of the history's folder with no name,
//! so that no other process reads it and the system frees it when this one ends, however it
//! ends.
//!
//! Must not know: what is written in it.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::tokens::Scratch;

/// The name the file has between being made and losing it. Every maker holds the history's
/// lock, so no two use it at once; one left by a process killed in between goes with the next.
const NAME: &str = "ids.tmp";

/// An open file that no name leads to.
#[derive(Debug)]
struct Unnamed {
    file: File,
    /// Where it was made, and another would be.
    dir: PathBuf,
}

/// New, empty room in `dir`, which must exist, for its owner alone.
pub fn ids_file(dir: &Path) -> io::Result<Box<dyn Scratch>> {
    Ok(Box::new(unnamed(dir)?))
}

fn unnamed(dir: &Path) -> io::Result<Unnamed> {
    let path = dir.join(NAME);
    unlink(&path)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    unlink(&path)?;
    Ok(Unnamed {
        file,
        dir: dir.to_path_buf(),
    })
}

/// Removes `path`; one that is not there is as good.
fn unlink(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

impl Scratch for Unnamed {
    fn read_at(&self, buf: &mut [u8], at: u64) -> io::Result<()> {
        self.file.read_exact_at(buf, at)
    }

    fn write_at(&self, buf: &[u8], at: u64) -> io::Result<()> {
        self.file.write_all_at(buf, at)
    }

    fn another(&self) -> io::Result<Box<dyn Scratch>> {
        ids_file(&self.dir)
    }
}

#[cfg(test)]
mod tests;
