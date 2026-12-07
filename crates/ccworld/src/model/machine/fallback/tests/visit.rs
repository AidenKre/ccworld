//! A visit changes a Done session and nothing else.

use super::{activity, run, step};

#[test]
fn a_visit_leaves_error_limited_and_anchored_alone() {
    let cases = [
        (
            "busy",
            "1000 busy - | 1000 StopFailure e=boom",
            "error:boom:1000",
        ),
        ("busy", "2000 idle 1600 | | quota=1500", "limited:1500"),
        ("idle", "1000 idle -", "anchored:0"),
    ];
    for (start, poll, want) in cases {
        let (mut t, _) = run(start, &[poll]);
        assert_eq!(t.activity(), &activity(want), "{want} before the visit");
        step(&mut t, "visit 5000");
        assert_eq!(t.activity(), &activity(want), "{want} after the visit");
    }
}
