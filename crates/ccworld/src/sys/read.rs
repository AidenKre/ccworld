//! Reading something to its end under a cap.
//!
//! Must not know: what is read.

use std::io::{self, Read};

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
