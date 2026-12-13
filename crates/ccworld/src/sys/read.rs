//! Opening a regular file to read, and reading something to its end under a cap.
//!
//! Must not know: what is read.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use super::open_regular;

/// Opens `path` to be read if it is a regular file (after following links), as `read_capped`
/// does, but leaves the reading, and so the cap, to the caller. `Ok(None)` when the path is
/// missing or is not a regular file.
pub fn open_for_read(path: &Path) -> io::Result<Option<File>> {
    match open_after_stat(path, || {}) {
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        other => other,
    }
}

/// `open_for_read`, running `between` after the type check and before the open: the window in
/// which another user can swap the path for a FIFO.
pub(super) fn open_after_stat(path: &Path, between: impl FnOnce()) -> io::Result<Option<File>> {
    if !fs::metadata(path)?.is_file() {
        return Ok(None);
    }
    between();
    // The check above can be stale by now, so the open must not block and the type is checked
    // again on the handle.
    open_regular(path)
}

/// Reads `reader` to its end if that is at most `max` bytes; `None` if there is more. `size`
/// is how much it is expected to hold, or 0 if that is not known.
pub(super) fn read_up_to(
    reader: &mut impl Read,
    size: u64,
    max: u64,
) -> io::Result<Option<Vec<u8>>> {
    // Made this big at once: grown by doubling, a 9 MB history file took 2 MB more to load.
    let mut bytes = Vec::with_capacity(usize::try_from(size.min(max)).unwrap_or(0));
    // One byte past the cap tells exactly `max` bytes from more, including a file that grew
    // after it was checked.
    reader.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= max).then_some(bytes))
}
