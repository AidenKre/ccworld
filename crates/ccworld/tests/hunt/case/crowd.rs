//! Counts the steps that make ships sail, to tell a crowd that can break rule 6's frame budget
//! from a single ship that cannot.
//!
//! Must not know: the app, the oracle or what a step is.

use std::collections::VecDeque;

/// Ticks over which ships made to sail count as one crowd: ten seconds.
const CROWD_TICKS: u64 = 50;
/// Ships sailing in or out within [`CROWD_TICKS`] that make the motion an event for rule 6: one or
/// two fit the frame budget by themselves.
const CROWD: usize = 3;

/// The ticks on which the last few ships were made to sail.
#[derive(Default)]
pub(super) struct Crowd {
    at: VecDeque<u64>,
}

impl Crowd {
    /// Notes a ship made to sail on `tick`; whether it makes a crowd with those within the last
    /// [`CROWD_TICKS`] ticks.
    pub(super) fn sail(&mut self, tick: u64) -> bool {
        while self
            .at
            .front()
            .is_some_and(|&t| tick.saturating_sub(t) >= CROWD_TICKS)
        {
            self.at.pop_front();
        }
        self.at.push_back(tick);
        self.at.len() >= CROWD
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_moves_within_ten_seconds_are_a_crowd() {
        let mut c = Crowd::default();
        assert!(!c.sail(0));
        assert!(!c.sail(20));
        assert!(c.sail(49));
    }

    #[test]
    fn moves_nine_seconds_apart_never_make_one() {
        let mut c = Crowd::default();
        for n in 0..10 {
            assert!(!c.sail(n * 45), "move {n}");
        }
    }

    #[test]
    fn a_move_exactly_ten_seconds_on_leaves_the_window() {
        let mut c = Crowd::default();
        assert!(!c.sail(0));
        assert!(!c.sail(10));
        assert!(!c.sail(50));
        assert!(c.sail(51));
    }
}
