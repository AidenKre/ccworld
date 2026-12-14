//! A [`Scratch`] in memory whose reads, writes and new room can be made to fail, and which
//! counts its reads and their bytes. The switches are the thread's own, so each test sets them for itself.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::Path;

use super::Scratch;

/// What is made to fail.
#[derive(Clone, Copy, Debug, Default)]
pub struct Faults {
    /// Every read.
    pub read: bool,
    /// Every write of more than nothing.
    pub write: bool,
    /// Making another.
    pub another: bool,
}

thread_local! {
    static FAULTS: Cell<Faults> = Cell::default();
    static READS: Cell<usize> = Cell::default();
    static BYTES: Cell<usize> = Cell::default();
    static LARGEST: Cell<usize> = Cell::default();
}

/// Sets what fails from now on.
pub fn fail(faults: Faults) {
    FAULTS.set(faults);
}

/// The reads made on this thread.
pub fn reads() -> usize {
    READS.get()
}

/// The bytes read on this thread.
pub fn bytes_read() -> usize {
    BYTES.get()
}

/// The bytes of the largest read on this thread since the last call.
pub fn largest_read() -> usize {
    LARGEST.take()
}

/// The bytes written.
#[derive(Debug, Default)]
struct Fake(RefCell<Vec<u8>>);

/// An empty one.
pub fn scratch() -> Box<dyn Scratch> {
    Box::<Fake>::default()
}

/// An empty one for any folder, as a collector is given its room.
pub fn new_scratch(_: &Path) -> io::Result<Box<dyn Scratch>> {
    Ok(scratch())
}

impl Scratch for Fake {
    fn read_at(&self, buf: &mut [u8], at: u64) -> io::Result<()> {
        READS.set(READS.get() + 1);
        BYTES.set(BYTES.get() + buf.len());
        LARGEST.set(LARGEST.get().max(buf.len()));
        let held = self.0.borrow();
        let at = usize::try_from(at).map_err(io::Error::other)?;
        let there = held.get(at..at + buf.len());
        match there.filter(|_| !FAULTS.get().read) {
            Some(there) => buf.copy_from_slice(there),
            None => return Err(io::ErrorKind::UnexpectedEof.into()),
        }
        Ok(())
    }

    fn write_at(&self, buf: &[u8], at: u64) -> io::Result<()> {
        if FAULTS.get().write && !buf.is_empty() {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let mut held = self.0.borrow_mut();
        let at = usize::try_from(at).map_err(io::Error::other)?;
        let end = at + buf.len();
        if held.len() < end {
            held.resize(end, 0);
        }
        held[at..end].copy_from_slice(buf);
        Ok(())
    }

    fn another(&self) -> io::Result<Box<dyn Scratch>> {
        if FAULTS.get().another {
            return Err(io::ErrorKind::StorageFull.into());
        }
        Ok(scratch())
    }
}
