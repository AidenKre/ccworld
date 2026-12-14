//! Sets of reply id hashes at about eight bytes an id: what the ledger holds. Every reply of
//! every transcript kept is in them, for as long as the process runs. [`Union`] answers for all
//! of them together without holding their ids a second time, wherever they are held.
//!
//! Must not know: what an id stands for, files, tokens.

use std::collections::HashSet;
use std::ops::Deref;

/// A set of id hashes, read as a slice in ascending order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdSet(Vec<u64>);

impl IdSet {
    /// Adds `id`; whether it was not there. Moves the ids after it, which averaged 3 us an id
    /// while one set grew to 100,000 and 13 us while it grew to 400,000 (Apple M4 Pro).
    pub fn insert(&mut self, id: u64) -> bool {
        let Err(at) = self.0.binary_search(&id) else {
            return false;
        };
        if self.0.len() == self.0.capacity() {
            // An eighth more, not twice: most files stop growing and would keep the spare.
            self.0.reserve_exact(self.0.len() / 8 + 4);
        }
        self.0.insert(at, id);
        true
    }

    /// Whether `id` is there, in the time of a binary search.
    pub fn holds(&self, id: u64) -> bool {
        self.0.binary_search(&id).is_ok()
    }
}

impl Deref for IdSet {
    type Target = [u64];

    fn deref(&self) -> &[u64] {
        &self.0
    }
}

impl FromIterator<u64> for IdSet {
    fn from_iter<T: IntoIterator<Item = u64>>(ids: T) -> IdSet {
        let mut ids: Vec<u64> = ids.into_iter().collect();
        ids.sort_unstable();
        ids.dedup();
        // A copy, not `shrink_to_fit`: macOS leaves a block of up to 32 KB as large as it was
        // unless more than half of it goes, though the capacity reads as the length.
        IdSet(ids.as_slice().to_vec())
    }
}

/// The bits the filter has for each id, at least. With [`PROBES`] probes fewer than one absent
/// id in a hundred is then taken for a maybe.
const BITS: usize = 10;
const PROBES: u64 = 7;
/// The fewest bits a filter has, so that a small one is not built again at every few ids.
const LEAST_BITS: usize = 1 << 13;
/// The searches of every set a reader makes before it holds an exact copy of the ids. Over
/// 7,700 sets a search took under 50 us and the copy of 345,000 ids 10 ms, whose 5 MB stay
/// in the process's footprint after it is dropped (Apple M4 Pro, macOS).
const SCANS: u32 = 1024;
/// The same for sets outside memory, where a search reads all of them, found or not: with the
/// copy at most five times the ids are read, however the replies are spread. Not one: a
/// filter at its fullest takes one new id in 120 for a maybe, so 6 passes in 100 over 50
/// new ids have two and would make the copy that filing the ids is there to avoid, but one
/// in 15,000 has five. A real run of 92 passes had no maybe at all.
const COSTLY_SCANS: u32 = 4;

/// Very many sets of ids, wherever they are, as a [`Union`] reads them.
pub trait Sets {
    /// The ids of all of them together, repeats included.
    fn total(&self) -> usize;
    /// Gives `take` each set, in ascending order, until it answers true; whether it did.
    fn find_set(&self, take: &mut dyn FnMut(&[u64]) -> bool) -> bool;
    /// Whether searching them reads them from outside memory.
    fn costly(&self) -> bool {
        false
    }
}

impl<'a, I: Iterator<Item = &'a [u64]> + Clone> Sets for I {
    fn total(&self) -> usize {
        self.clone().map(<[u64]>::len).sum()
    }

    fn find_set(&self, take: &mut dyn FnMut(&[u64]) -> bool) -> bool {
        self.clone().any(take)
    }
}

/// A Bloom filter: its "no" is certain, its "yes" only a maybe.
#[derive(Clone, Debug, Default)]
struct Filter {
    words: Vec<u64>,
    added: usize,
}

/// The word and the bit in it of each probe for `id` in a filter of `words` words, which are a
/// power of two.
fn probes(words: usize, id: u64) -> impl Iterator<Item = (usize, u64)> {
    let mask = (words as u64 * 64).wrapping_sub(1);
    // Mixed, since the top bits of FNV-1a alone hardly differ between ids that differ at the end.
    let hash = id.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let (first, step) = (hash >> 32, (hash >> 11) | 1);
    (0..PROBES).map(move |n| {
        let bit = first.wrapping_add(n.wrapping_mul(step)) & mask;
        (
            usize::try_from(bit / 64).unwrap_or_default(),
            1 << (bit % 64),
        )
    })
}

impl Filter {
    /// A filter of the ids in `sets`, sized for `times` as many.
    fn of(sets: &impl Sets, times: usize) -> Filter {
        let room = sets.total() * times;
        let bits = (room * BITS).next_power_of_two().max(LEAST_BITS);
        let mut filter = Filter {
            words: vec![0; bits / 64],
            added: 0,
        };
        sets.find_set(&mut |set| {
            for &id in set {
                filter.mark(id);
            }
            false
        });
        filter
    }

    fn mark(&mut self, id: u64) {
        for (word, bit) in probes(self.words.len(), id) {
            if let Some(word) = self.words.get_mut(word) {
                *word |= bit;
            }
        }
        self.added += 1;
    }

    fn may_hold(&self, id: u64) -> bool {
        probes(self.words.len(), id)
            .all(|(word, bit)| self.words.get(word).is_some_and(|w| w & bit != 0))
    }

    fn full(&self) -> bool {
        self.added * BITS >= self.words.len() * 64
    }
}

/// What answers whether any of very many sets holds an id, in [`BITS`] bits an id when it is
/// fullest, up to four times that just after it grew. The sets stay with the caller, who passes
/// all of them each time: a "no" comes from a filter, and a "maybe" is checked against them.
///
/// A set may only gain ids while its union lives, each through [`Union::add`] if no set held
/// it. When a set goes, a new union is built.
#[derive(Clone, Debug, Default)]
pub struct Union {
    filter: Filter,
    /// Searches of every set counted since [`Union::rest`].
    scans: u32,
    /// A copy of the set the last search found its id in: the ids asked next are often there
    /// too, as when a resumed session's copy of earlier replies is read.
    run: IdSet,
    /// Every id of the sets, while searching them has been too slow.
    exact: Option<Exact>,
}

/// An exact copy of the ids: one block of them as they were, in order, so that it takes no
/// more room than they do, and those taken in since.
#[derive(Clone, Debug, Default)]
struct Exact {
    copied: Vec<u64>,
    added: HashSet<u64>,
}

impl Exact {
    fn of(sets: &impl Sets) -> Exact {
        // Reserved in full: a block grown by doubling leaves the old one in the footprint.
        let mut copied = Vec::with_capacity(sets.total());
        sets.find_set(&mut |set| {
            copied.extend_from_slice(set);
            false
        });
        copied.sort_unstable();
        Exact {
            copied,
            added: HashSet::new(),
        }
    }

    fn holds(&self, id: u64) -> bool {
        self.copied.binary_search(&id).is_ok() || self.added.contains(&id)
    }
}

/// Equal whatever they hold: a union says nothing its sets do not, so it is no part of what
/// makes two of their holders equal.
impl PartialEq for Union {
    fn eq(&self, _: &Union) -> bool {
        true
    }
}

impl Eq for Union {}

impl Union {
    /// The union of `sets`.
    pub fn of(sets: &impl Sets) -> Union {
        Union {
            filter: Filter::of(sets, 1),
            ..Union::default()
        }
    }

    /// Takes in `id`, which no set held. `sets` are read when the filter is full and is built
    /// again, at least twice as large.
    pub fn add(&mut self, id: u64, sets: &impl Sets) {
        if self.filter.full() {
            self.filter = Filter::of(sets, 2);
        }
        self.filter.mark(id);
        if let Some(exact) = &mut self.exact {
            exact.added.insert(id);
        }
    }

    /// Whether a set holds `id`, where that is known without searching them.
    pub fn sure(&self, id: u64) -> Option<bool> {
        if !self.filter.may_hold(id) {
            return Some(false);
        }
        if self.run.holds(id) {
            return Some(true);
        }
        self.exact.as_ref().map(|exact| exact.holds(id))
    }

    /// Whether one of `sets` holds `id`.
    pub fn holds(&self, id: u64, sets: &impl Sets) -> bool {
        self.sure(id)
            .unwrap_or_else(|| sets.find_set(&mut |set| set.binary_search(&id).is_ok()))
    }

    /// Searches `sets` for an `id` that [`Union::sure`] could not answer. After [`SCANS`]
    /// searches, [`COSTLY_SCANS`] of costly sets, it copies their ids instead, so that the
    /// rest cost none, until [`Union::rest`].
    pub fn find(&mut self, id: u64, sets: &impl Sets) -> bool {
        let costly = sets.costly();
        if self.scans < if costly { COSTLY_SCANS } else { SCANS } {
            let run = &mut self.run.0;
            let found = sets.find_set(&mut |set| {
                let here = set.binary_search(&id).is_ok();
                if here {
                    run.clear();
                    run.extend_from_slice(set);
                }
                here
            });
            // In memory, not counted when nothing holds the id: the filter's false maybes are
            // few however many ids are new, and a first reading is all of them. Costly sets
            // are bounded by what is read, whatever the answer.
            self.scans += u32::from(found || costly);
            return found;
        }
        self.exact.get_or_insert_with(|| Exact::of(sets)).holds(id)
    }

    /// Drops the copies and counts searches from nothing again.
    pub fn rest(&mut self) {
        self.scans = 0;
        self.run = IdSet::default();
        self.exact = None;
    }

    /// Whether a copy of every id is held now.
    #[cfg(test)]
    pub fn copied(&self) -> bool {
        self.exact.is_some()
    }
}

#[cfg(test)]
mod tests;
