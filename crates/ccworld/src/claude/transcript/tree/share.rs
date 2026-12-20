//! Which of the files not written lately a look goes over.
//!
//! Must not know: how folders are read, what the files or folders stand for.

/// Looks it takes to go over every file of a folder that did not change.
pub const ROUNDS: usize = 6;

/// About the most files written lately that one look of [`Share::Warm`] stats in one folder.
/// A folder with more has them looked at in turns, so that a session with a thousand agent
/// files does not cost a thousand stats a second; the looks over the whole tree, which stat
/// every warm file, bound how late one is seen.
pub const WARM_PER_LOOK: usize = 64;

/// Which of the files not written lately a look goes over, apart from those it does not know.
#[derive(Clone, Copy)]
pub enum Share {
    /// One in [`ROUNDS`] of them.
    Rounds,
    /// None, and of the files written lately about [`WARM_PER_LOOK`] a folder.
    Warm,
}

impl Share {
    /// Whether the `index`th of a folder's `warm` files written lately waits for a later
    /// look than the look number `looks`.
    pub(super) fn rests(self, index: usize, warm: usize, looks: usize) -> bool {
        let turns = warm.div_ceil(WARM_PER_LOOK).max(1);
        matches!(self, Share::Warm) && !(index + looks).is_multiple_of(turns)
    }
}

/// The place of the file called `name` among the parts of any sweep. Chosen by the name, so
/// that a folder listed in another order at its next read still has each file looked at once
/// in a sweep.
fn hash(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// The look of a round that goes over the file called `name`.
pub(super) fn turn(name: &str) -> usize {
    usize::try_from(hash(name)).unwrap_or(0) % ROUNDS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_warm_look_leaves_some_of_many_warm_files_for_later() {
        let looked = |warm: usize, look: usize| -> usize {
            (0..warm)
                .filter(|&i| !Share::Warm.rests(i, warm, look))
                .count()
        };
        assert_eq!(looked(0, 1), 0);
        assert_eq!(looked(WARM_PER_LOOK, 1), WARM_PER_LOOK);
        let many = 3 * WARM_PER_LOOK + 1;
        let mut times = vec![0; many];
        for look in 0..4 {
            assert!(looked(many, look) <= WARM_PER_LOOK);
            for (i, seen) in times.iter_mut().enumerate() {
                *seen += u32::from(!Share::Warm.rests(i, many, look));
            }
        }
        assert!(times.iter().all(|&n| n == 1), "each once in four looks");
        assert!((0..many).all(|i| !Share::Rounds.rests(i, many, 1)));
    }
}
