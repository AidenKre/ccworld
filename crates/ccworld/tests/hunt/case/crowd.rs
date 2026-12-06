//! Tells when ships sailing in or out are a one-shot event for rule 6 (spec 136: sail-in and
//! sail-off are one-shot motion, not ambient), from the steps that make them sail, not from the
//! app's own state. One ship at a time fits the frame budget by itself; several moving together
//! do not.
//!
//! Must not know: the app, the files or what the rules say beyond that budget.

/// Ticks over which ships made to sail count as one crowd: ten seconds.
pub(super) const CROWD_TICKS: u64 = 50;

/// Ships sailing within [`CROWD_TICKS`] that make a crowd.
pub(super) const CROWD: usize = 3;

/// Ticks within which two ships sail at once: the app finds a session on a file scan that runs
/// once a second, so ships made to sail within one scan sail in together, and a ship that goes
/// as another comes moves with it. A pair further apart than this overlaps for less than a
/// ship's own motion and fits the budget (a pair counted at ten seconds apart dropped the
/// smoke's judged share below its floor).
pub(super) const PAIR_TICKS: u64 = 5;

/// The ticks at which ships were made to sail, one entry per ship, oldest first.
#[derive(Default)]
pub(super) struct Sailing(Vec<u64>);

impl Sailing {
    /// Notes `ships` made to sail at `tick`, and says whether the motion now is an event: a
    /// crowd within [`CROWD_TICKS`], or a pair within [`PAIR_TICKS`].
    pub(super) fn note(&mut self, ships: u32, tick: u64) -> bool {
        self.0.retain(|t| tick.saturating_sub(*t) <= CROWD_TICKS);
        self.0.extend((0..ships).map(|_| tick));
        self.0.len() >= CROWD || self.0.windows(2).any(|w| w[1] - w[0] <= PAIR_TICKS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_ship_is_no_event_and_two_at_once_are() {
        let mut s = Sailing::default();
        assert!(!s.note(1, 100));
        assert!(s.note(1, 101), "a pair a tick apart sails together");
        let mut s = Sailing::default();
        assert!(s.note(2, 7), "two ships at one tick are a pair");
    }

    #[test]
    fn two_ships_a_scan_apart_sail_alone_and_three_in_ten_seconds_are_a_crowd() {
        let mut s = Sailing::default();
        assert!(!s.note(1, 10));
        assert!(!s.note(1, 10 + PAIR_TICKS + 1));
        assert!(
            s.note(1, 10 + CROWD_TICKS),
            "the third ship within ten seconds"
        );
        let mut s = Sailing::default();
        assert!(!s.note(1, 10));
        assert!(!s.note(1, 30));
        assert!(
            !s.note(1, 10 + CROWD_TICKS + 1),
            "the first has sailed in by then"
        );
    }

    #[test]
    fn the_window_forgets_ships_that_sailed_long_ago() {
        let mut s = Sailing::default();
        assert!(s.note(2, 0));
        assert!(!s.note(1, CROWD_TICKS + 1));
        assert!(!s.note(1, 2 * CROWD_TICKS + 10));
    }
}
