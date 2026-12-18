//! A search of an ordered slice that starts where the last one ended. Lookups that come in the
//! order of the slice find each other's neighbours in the cache and in a few steps; lookups in
//! any other order cost no more than about twice a binary search.
//!
//! Must not know: records, paths, what the slice holds.

use std::cmp::Ordering;

/// Where `order` says an element is among `items`, as [`slice::binary_search_by`] does: `Ok`
/// with the place of the element that is `Equal`, or `Err` with the place one would go. Starts
/// at `hint`, which may be any number. `order` says how an element compares to what is looked
/// for, and items must be in the order it assumes, each different.
pub(super) fn search<T>(
    items: &[T],
    hint: usize,
    mut order: impl FnMut(&T) -> Ordering,
) -> Result<usize, usize> {
    let Some(last) = items.len().checked_sub(1) else {
        return Err(0);
    };
    let at = hint.min(last);
    // `below` is the first place that may hold the element, `above` the first that cannot.
    let (mut below, mut above) = (0, items.len());
    match order(&items[at]) {
        Ordering::Equal => return Ok(at),
        Ordering::Less => {
            below = at + 1;
            let mut step = 1;
            while let Some(i) = at.checked_add(step).filter(|&i| i < items.len()) {
                match order(&items[i]) {
                    Ordering::Equal => return Ok(i),
                    Ordering::Less => below = i + 1,
                    Ordering::Greater => {
                        above = i;
                        break;
                    }
                }
                step *= 2;
            }
        }
        Ordering::Greater => {
            above = at;
            let mut step = 1;
            while let Some(i) = at.checked_sub(step) {
                match order(&items[i]) {
                    Ordering::Equal => return Ok(i),
                    Ordering::Less => {
                        below = i + 1;
                        break;
                    }
                    Ordering::Greater => above = i,
                }
                step *= 2;
            }
        }
    }
    items[below..above]
        .binary_search_by(order)
        .map(|i| below + i)
        .map_err(|i| below + i)
}

#[cfg(test)]
mod tests;
