//! Whether a transcript line a step writes reaches the disk. The hunt writes it under the
//! project directory named after the session's working directory, one path component, which a
//! file system holds only up to `NAME_MAX` bytes.
//!
//! Must not know: the app or the screen.

use super::Oracle;
use crate::payload;
use crate::steps::{Line, NAMES};

/// The most bytes a file system takes in one path component.
const NAME_MAX: usize = 255;

impl Oracle {
    /// A transcript line for `slot`. Under a name whose project directory is too long the line
    /// is never written, so what follows is not the oracle's to say.
    pub(super) fn transcript_line(&mut self, slot: u8, line: Line) {
        let name = self.slots.get(usize::from(slot)).map_or(0, |s| s.name);
        if !fits(name) {
            return self
                .lose("a transcript line was never written: its directory name is too long");
        }
        self.transcript(slot, line);
    }
}

/// Whether the project directory of a session called `name`, an index of `NAMES` as the case
/// reads it, fits in one path component.
fn fits(name: u8) -> bool {
    let name = NAMES[usize::from(name) % NAMES.len()];
    payload::transcript_rel(0, name)
        .split('/')
        .next()
        .is_some_and(|dir| dir.len() <= NAME_MAX)
}

#[cfg(test)]
mod tests {
    use super::fits;

    #[test]
    fn only_the_long_name_is_too_long_for_a_directory() {
        let long: Vec<u8> = (0..=21).filter(|n| !fits(*n)).collect();
        assert_eq!(long, [10]);
    }
}
