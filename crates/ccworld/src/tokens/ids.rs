//! Sets of reply id hashes at about eight bytes an id: what the ledger holds. Every reply of
//! every transcript kept is in them, for as long as the process runs.
//!
//! Must not know: what an id stands for, files, tokens.

use std::collections::BTreeMap;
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

/// The part of a [`Known`] an id is in, one of 1,024. Mixed first: the top bits of FNV-1a
/// alone put 20,000 ids that differ only at the end into about 300 parts.
fn part(id: u64) -> u64 {
    id.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 54
}

/// One set of very many ids, held in parts so that adding one moves about a thousandth of
/// them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known(BTreeMap<u64, IdSet>);

impl Known {
    /// Adds `id`.
    pub fn insert(&mut self, id: u64) {
        self.0.entry(part(id)).or_default().insert(id);
    }

    /// Whether `id` was added.
    pub fn holds(&self, id: u64) -> bool {
        self.0.get(&part(id)).is_some_and(|ids| ids.holds(id))
    }
}

impl<'a> FromIterator<&'a u64> for Known {
    fn from_iter<T: IntoIterator<Item = &'a u64>>(ids: T) -> Known {
        // Sorted once a part, not inserted one by one: a load builds this from every id, in
        // the keeper's hook too, which has little time.
        let mut parts: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for &id in ids {
            parts.entry(part(id)).or_default().push(id);
        }
        let parts = parts.into_iter();
        Known(parts.map(|(k, v)| (k, v.into_iter().collect())).collect())
    }
}

#[cfg(test)]
mod tests;
