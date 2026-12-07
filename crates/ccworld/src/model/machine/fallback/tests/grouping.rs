//! The same facts give the same state whether one poll reads them or several do.

use super::{activity, run, transitions};

#[test]
fn a_plan_limit_read_with_a_newer_busy_status_holds_a_hooked_session() {
    // Hunt seed 832617: read in one poll, the busy status made the line stale.
    let start = "1000 idle - | 1000 SessionStart s=startup";
    for polls in [
        [
            start,
            "2000 busy 1800 | | quota=1500",
            "3000 busy 1800 | | quota=1500",
        ],
        [
            start,
            "1600 idle - | | quota=1500",
            "3000 busy 1800 | | quota=1500",
        ],
    ] {
        let (t, out) = run("idle", &polls);
        assert_eq!(t.activity(), &activity("limited:1500"), "{polls:?}");
        assert_eq!(out, transitions("limit:1500"), "{polls:?}");
    }
}

#[test]
fn a_plan_limit_read_with_a_newer_busy_status_starts_a_turn_without_hooks() {
    for polls in [
        [
            "2000 busy 1800 | | quota=1500",
            "3000 busy 1800 | | quota=1500",
        ],
        [
            "1600 idle 1000 | | quota=1500",
            "3000 busy 1800 | | quota=1500",
        ],
    ] {
        let (t, out) = run("idle", &polls);
        assert_eq!(t.activity(), &activity("working"), "{polls:?}");
        assert_eq!(out, transitions("limit:1500"), "{polls:?}");
        assert_eq!(t.turn_started_ms(), Some(1800), "{polls:?}");
    }
}
