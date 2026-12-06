//! A busy status stamped after a turn end is a new turn, whenever the poll reads it.

use super::run;
use crate::model::types::Activity;

#[test]
fn no_hooks_a_busy_change_after_the_turn_end_is_working() {
    for polls in [
        // The turn end and the next turn's busy status are read in the same poll.
        &[
            "1000 busy 500",
            "3000 busy 2000 | | end=1500",
            "4000 busy 2000",
        ][..],
        // The busy status is read a poll before the turn end it follows.
        &[
            "1000 busy 500",
            "2500 busy 2000",
            "3000 busy 2000 | | end=1500",
            "4000 busy 2000",
        ][..],
    ] {
        let (t, _) = run("busy", polls);
        assert_eq!(t.activity(), &Activity::Working, "{polls:?}");
        assert_eq!(t.turn_started_ms(), Some(2000), "{polls:?}");
    }
}
