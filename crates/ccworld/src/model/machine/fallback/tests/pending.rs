//! A pending rate limit never overwrites a newer state the session reached while it waited.

use super::{activity, run, transitions};
use crate::model::machine::Tracker;
use crate::model::types::{Activity, Transition};

/// The state and every transition after the polls, for a session that started busy.
fn ends(polls: &[&str]) -> (Activity, Vec<Transition>) {
    let (t, out): (Tracker, _) = run("busy", polls);
    (t.activity().clone(), out)
}

#[test]
fn a_newer_server_error_is_not_replaced_by_an_older_pending_rate_limit() {
    let polls = [
        "2000 busy - | | err=1000:rate_limit line=1000",
        "20000 busy - | | err=20000:server_error line=20000",
        "100000 busy -",
    ];
    assert_eq!(
        ends(&polls),
        (
            activity("error:server_error:20000"),
            transitions("errored:server_error:20000")
        )
    );
}

#[test]
fn a_hooked_server_error_after_a_pending_rate_limit_stays() {
    let polls = [
        "1000 busy - | 1000 StopFailure e=rate_limit",
        "20000 busy - | 20000 StopFailure e=server_error",
        "61000 busy -",
    ];
    assert_eq!(
        ends(&polls),
        (
            activity("error:server_error:20000"),
            transitions("errored:server_error:20000")
        )
    );
}

#[test]
fn a_stop_after_a_pending_rate_limit_stays_done() {
    let polls = [
        "1000 busy - | 1000 StopFailure e=rate_limit",
        "30000 busy - | 30000 Stop",
        "61000 idle 30500",
    ];
    assert_eq!(ends(&polls), (activity("done:30000"), vec![]));
}

#[test]
fn a_stop_older_than_the_pending_rate_limit_does_not_cancel_it() {
    let polls = [
        "5000 busy - | 5000 StopFailure e=rate_limit",
        "6000 busy - | 4000 Stop",
        "65000 busy -",
    ];
    assert_eq!(
        ends(&polls),
        (
            activity("error:rate_limit:5000"),
            transitions("errored:rate_limit:5000")
        )
    );
}

#[test]
fn a_stop_at_the_same_instant_as_the_rate_limit_does_not_cancel_it() {
    let polls = [
        "5000 busy - | 5000 StopFailure e=rate_limit",
        "6000 busy - | 5000 Stop",
        "65000 busy -",
    ];
    assert_eq!(
        ends(&polls),
        (
            activity("error:rate_limit:5000"),
            transitions("errored:rate_limit:5000")
        )
    );
}

#[test]
fn a_resumed_session_is_not_replaced_by_an_older_pending_rate_limit() {
    let polls = [
        "1000 busy - | 1000 StopFailure e=rate_limit",
        "10000 busy - | 10000 SessionStart s=resume",
        "61000 busy -",
    ];
    assert_eq!(ends(&polls), (activity("anchored:10000"), vec![]));
}

#[test]
fn an_older_transcript_error_does_not_cancel_a_newer_hooked_rate_limit() {
    let polls = [
        "3500 busy - | | err=3000:overloaded line=3000",
        "5000 busy - | 5000 StopFailure e=rate_limit | err=3000:overloaded line=3000",
        "65000 busy - | | err=3000:overloaded line=3000",
    ];
    let (end, _) = ends(&polls);
    assert_eq!(end, activity("error:rate_limit:5000"));
}
