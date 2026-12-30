//! Which clashes hang together, and the number each such tangle of sessions goes by.
//!
//! Must not know: files, edits, colours, what a number is shown as.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::types::Clash;

#[cfg(test)]
mod tests;

/// Gives every clash of `now`, by the id of the session that is told, the number of its tangle:
/// the sessions joined by the clashes that hold, however many steps apart. `met` has every
/// session each one clashes with, not only the one it is told of, since an edit can change who
/// is told of whom while every clash holds. A tangle goes on under the lowest number one of its
/// sessions had in `before` that no other tangle has taken, and a new one takes the lowest
/// number nobody has, so a number changes only when tangles join or part.
pub(super) fn number(
    before: &BTreeMap<String, Clash>,
    met: &BTreeMap<String, BTreeSet<String>>,
    now: &mut BTreeMap<String, Clash>,
) {
    let tangles = tangles(met);
    let mut taken: BTreeSet<u32> = BTreeSet::new();
    let mut given: Vec<Option<u32>> = Vec::with_capacity(tangles.len());
    for ids in &tangles {
        let had = ids.iter().filter_map(|id| before.get(id)).map(|c| c.tangle);
        let kept = had.filter(|n| !taken.contains(n)).min();
        taken.extend(kept);
        given.push(kept);
    }
    for (ids, kept) in tangles.iter().zip(given) {
        let free = || (0..=u32::MAX).find(|n| !taken.contains(n));
        let number = kept.or_else(free).unwrap_or(u32::MAX);
        taken.insert(number);
        for id in ids {
            if let Some(clash) = now.get_mut(id) {
                clash.tangle = number;
            }
        }
    }
}

/// The sessions of `met` in sets, each holding all that a chain of clashes joins, in the
/// order of each set's first id.
fn tangles(met: &BTreeMap<String, BTreeSet<String>>) -> Vec<BTreeSet<String>> {
    let mut sets: Vec<BTreeSet<String>> = Vec::new();
    for (id, others) in met {
        let mut joined = others.clone();
        joined.insert(id.clone());
        sets.retain_mut(|set| {
            let apart = set.is_disjoint(&joined);
            if !apart {
                joined.append(set);
            }
            apart
        });
        sets.push(joined);
    }
    sets.sort();
    sets
}
