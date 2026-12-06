//! A plan limit that has already lifted when it is read, and plan limits that follow one another.

use super::{activity, run, transitions};

#[test]
fn a_lifted_quota_after_a_rate_limit_stop_failure_anchors_without_an_error() {
    // The StopFailure is read first, the transcript only after the reset at 100 000.
    let (t, out) = run(
        "busy",
        &[
            "1000 busy - | 1000 StopFailure e=rate_limit",
            "100000 idle 1500 | | quota=1000",
        ],
    );
    assert_eq!(t.activity(), &activity("anchored:100000"), "late read");
    assert_eq!(out, transitions(""), "late read: transitions");
    assert_eq!(t.plan_limit(), None, "late read: plan limit");

    // Startup replay: the event and the transcript arrive in one step.
    let (t, out) = run(
        "busy",
        &["200000 idle 1500 | 1000 StopFailure e=rate_limit | quota=1000"],
    );
    assert_eq!(t.activity(), &activity("anchored:200000"), "replay");
    assert_eq!(out, transitions(""), "replay: transitions");
}
