//! The six quadrants of the fishing grounds, the two slots of one side and row each, and which
//! slot a ship that has worked before goes back to. A quadrant is numbered as its lowest slot.
//!
//! Must not know: sessions, files, where a view puts the slots.

use super::{FISHING, Slot};
use crate::world::geo::CX;

/// Whether two fishing slots make up one quadrant: the same side of the island and the same
/// row.
pub(super) fn same_quadrant(a: &Slot, b: &Slot) -> bool {
    (a.x < CX) == (b.x < CX) && a.row == b.row
}

/// The quadrant of fishing slot `number`, the same in every view: a view swaps numbers only
/// between the two slots of a quadrant.
fn quadrant(number: usize) -> usize {
    FISHING
        .iter()
        .position(|s| same_quadrant(s, &FISHING[number]))
        .unwrap_or(number)
}

/// The square of the distance between the middles of two quadrants, doubled so that it stays
/// whole. Taken from `FISHING`, not from the view, so a resize cannot change which quadrant is
/// nearest.
fn apart(a: usize, b: usize) -> i64 {
    let twice_middle = |q: usize| {
        FISHING
            .iter()
            .enumerate()
            .filter(|&(n, _)| quadrant(n) == q)
            .fold((0, 0), |(x, y), (_, s)| {
                (x + i64::from(s.x), y + i64::from(s.y))
            })
    };
    let ((ax, ay), (bx, by)) = (twice_middle(a), twice_middle(b));
    (ax - bx).pow(2) + (ay - by).pow(2)
}

/// The number a ship that last held `last` takes, of those `free` says nobody holds: `last`
/// itself, else one of its quadrant, else one of the nearest quadrant with room, ties to the
/// lower numbered. `None` when the fishing grounds are full.
pub(super) fn back(last: usize, free: impl Fn(usize) -> bool) -> Option<usize> {
    if free(last) {
        return Some(last);
    }
    let home = quadrant(last);
    (0..FISHING.len())
        .filter(|&n| free(n))
        .min_by_key(|&n| (apart(home, quadrant(n)), quadrant(n), n))
}
