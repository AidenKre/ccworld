//! Which ticks of an animated entry cannot change the picture: a tick is held when nothing
//! that moves on a schedule steps in it and no ship's hull changes its row. Used by the pin
//! checks to derive what an entry promises from the constants its animation runs on.
//!
//! Must not know: how any of it is drawn, or what an entry shows.

use crate::world::fixed::{Fx, secs};
use crate::world::fleet_draw::bob_row;

/// A test of whether the picture moves at tick `i` (from tick `i - 1`).
pub(super) type Mover<'a> = &'a dyn Fn(u64) -> bool;

/// Whether some tick in `1..n` is moved by none of `movers`.
pub(super) fn has_held_tick(n: u64, movers: &[Mover]) -> bool {
    (1..n).any(|i| !movers.iter().any(|m| m(i)))
}

/// A layer that steps once every `period_ms`, its steps falling on multiples of `period_ms`
/// less `offset_ms`, seen at ticks `frame_ms` apart.
pub(super) fn steps_every(frame_ms: u64, period_ms: u64, offset_ms: u64) -> impl Fn(u64) -> bool {
    move |i| (i * frame_ms + offset_ms) / period_ms != ((i - 1) * frame_ms + offset_ms) / period_ms
}

/// A motion that runs for the first `ms` of the entry and is still going at tick `i`.
pub(super) fn runs_until(frame_ms: u64, ms: u64) -> impl Fn(u64) -> bool {
    move |i| (i - 1) * frame_ms < ms
}

/// Hulls bobbing at `rate` on a view of scale `k`, each starting at one of `phases`, that
/// change row at tick `i`.
pub(super) fn bobs(rate: Fx, k: i32, phases: Vec<i32>, frame_ms: u64) -> impl Fn(u64) -> bool {
    move |i| {
        phases.iter().any(|&p| {
            bob_row(rate, k, p, secs(i * frame_ms)) != bob_row(rate, k, p, secs((i - 1) * frame_ms))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tick_no_mover_steps_in_is_held() {
        let every_other = |i: u64| i.is_multiple_of(2);
        let every_third = |i: u64| i.is_multiple_of(3);
        // Tick 1 is moved by neither.
        assert!(has_held_tick(2, &[&every_other, &every_third]));
        assert!(has_held_tick(6, &[&every_other, &every_third]));
        // From tick 2 on, one of them always moves: 2 and 4 by the first, 3 by the second.
        let from_two = |i: u64| i == 1 || every_other(i) || every_third(i);
        assert!(!has_held_tick(5, &[&from_two]));
        assert!(has_held_tick(6, &[&from_two]));
        assert!(!has_held_tick(1, &[]));
        assert!(has_held_tick(2, &[]));
    }

    #[test]
    fn a_layer_steps_on_the_multiples_of_its_period() {
        let step = steps_every(200, 800, 0);
        let moved: Vec<u64> = (1..10).filter(|&i| step(i)).collect();
        assert_eq!(moved, [4, 8]);
        let late = steps_every(200, 600, 150);
        let moved: Vec<u64> = (1..10).filter(|&i| late(i)).collect();
        assert_eq!(moved, [3, 6, 9]);
    }

    #[test]
    fn a_motion_runs_for_its_first_milliseconds() {
        let run = runs_until(200, 1_400);
        let moved: Vec<u64> = (1..12).filter(|&i| run(i)).collect();
        assert_eq!(moved, [1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn bobbing_hulls_change_row_only_when_the_rounded_offset_does() {
        // A rate of nothing never moves a hull; a quick one does.
        assert!(!(1..20).any(|i| bobs(0, 2, vec![0, 300], 200)(i)));
        assert!((1..20).any(|i| bobs(402, 2, vec![0], 200)(i)));
        // The same ship is held or moved by the rate it bobs at.
        let slow = (1..40).filter(|&i| bobs(100, 2, vec![0], 200)(i)).count();
        let fast = (1..40).filter(|&i| bobs(800, 2, vec![0], 200)(i)).count();
        assert!(slow < fast, "{slow} {fast}");
    }
}
