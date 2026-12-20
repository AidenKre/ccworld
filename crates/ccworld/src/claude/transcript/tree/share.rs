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

/// The time it takes [`Share::Hourly`] to go over every file that is not owned, in
/// milliseconds.
pub const SWEEP_MS: u64 = 3_600_000;

/// The parts a sweep of [`SWEEP_MS`] is cut into: one for each look of a worker that looks
/// every 10 s.
const SLOTS: u64 = 360;

/// The length of one of them, in milliseconds.
const SLOT_MS: u64 = SWEEP_MS / SLOTS;

/// Which of the files not written lately a look goes over, apart from those it does not know.
#[derive(Clone, Copy)]
pub enum Share<'a> {
    /// One in [`ROUNDS`] of them.
    Rounds,
    /// Those that are owned, one in [`ROUNDS`]; every other once in [`SWEEP_MS`] by the
    /// clock, an even part of them at a time. `owns` says whether the file or folder called
    /// `name` in a folder of `level` is owned, and all that an owned folder holds is.
    Hourly {
        /// See above.
        owns: &'a dyn Fn(u8, &str) -> bool,
    },
    /// None, and of the files written lately about [`WARM_PER_LOOK`] a folder.
    Warm,
}

impl Share<'_> {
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

/// The slots the clock passed since the look before, which an hourly look goes over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Slots {
    /// The latest of them.
    last: u64,
    /// How many there are.
    count: u64,
}

impl Slots {
    /// Those of a look at `now_ms` after one at `before_ms`, `None` at the first. A clock
    /// that went back gives the slot it now reads.
    pub(super) fn since(before_ms: Option<u64>, now_ms: u64) -> Slots {
        let last = now_ms / SLOT_MS;
        let count = match before_ms.map(|ms| ms / SLOT_MS) {
            Some(before) if before <= last => (last - before).min(SLOTS),
            _ => 1,
        };
        Slots { last, count }
    }

    /// Whether the file called `name` is in one of them.
    pub(super) fn holds(self, name: &str) -> bool {
        let slot = u64::from(hash(name)) % SLOTS;
        (self.last % SLOTS + SLOTS - slot) % SLOTS < self.count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        (0..1_000).map(|n| format!("agent-{n:04}.jsonl")).collect()
    }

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

    #[test]
    fn looks_ten_seconds_apart_go_over_each_name_once_an_hour_in_even_parts() {
        let names = names();
        let mut times = vec![0; names.len()];
        let start = 1_000 * SWEEP_MS + 7;
        let mut before = start;
        let mut most = 0;
        for look in 1..=SLOTS {
            let now = start + look * SLOT_MS;
            let slots = Slots::since(Some(before), now);
            before = now;
            let mut part = 0;
            for (name, seen) in names.iter().zip(&mut times) {
                if slots.holds(name) {
                    *seen += 1;
                    part += 1;
                }
            }
            most = most.max(part);
        }
        assert!(times.iter().all(|&n| n == 1), "{times:?}");
        // 1,000 names in 360 slots: under 3 each on average.
        assert!(most <= 10, "{most}");
    }

    #[test]
    fn the_slots_passed_since_the_look_before_are_all_gone_over() {
        let at = 5_000 * SLOT_MS;
        let count = |before, now| {
            let slots = Slots::since(before, now);
            names().iter().filter(|n| slots.holds(n)).count()
        };
        let one = count(Some(at - SLOT_MS), at);
        assert!(one > 0 && one < 20, "{one}");
        assert_eq!(count(Some(at), at + 1), 0, "the same slot again");
        assert_eq!(count(None, at), one, "the first look");
        assert_eq!(count(Some(at + SWEEP_MS), at), one, "a clock gone back");
        let three: usize = (0..3).map(|k| count(None, at - k * SLOT_MS)).sum();
        assert_eq!(count(Some(at - 3 * SLOT_MS), at), three);
        assert_eq!(count(Some(at - SWEEP_MS), at), 1_000);
        assert_eq!(count(Some(at - 9 * SWEEP_MS), at), 1_000, "after a sleep");
    }
}
