//! Adversarial edges of spec rows R14 and R16 across the fleet: which focus reports visit,
//! how fast a gone session leaves, and that a plan limit asks for no attention.

use super::tests::{START, activity, file, fleet, quota, snap, stop};
use crate::model::types::Activity;

#[test]
fn a_focus_report_while_working_does_not_anchor_the_next_done() {
    let mut f = fleet();
    let a = [file("a", 7, true, 1)];
    let mut s = snap(START + 1, &a, vec![]);
    s.focused.insert(7);
    f.update(&s);
    assert_eq!(activity(&f, "a", START + 1), Activity::Working);
    f.update(&snap(START + 2, &a, vec![stop("a", START + 2)]));
    let done = Activity::Done {
        since_ms: START + 2,
    };
    assert_eq!(activity(&f, "a", START + 3), done);
}

#[test]
fn a_focus_report_for_another_pid_leaves_a_done_alone() {
    let mut f = fleet();
    let files = [file("a", 7, true, 1), file("b", 8, true, 2)];
    f.update(&snap(START + 1, &files, vec![stop("a", START + 1)]));
    let mut s = snap(START + 2, &files, vec![]);
    s.focused.extend([8, 9, 0, u32::MAX]);
    f.update(&s);
    let done = Activity::Done {
        since_ms: START + 1,
    };
    assert_eq!(activity(&f, "a", START + 3), done);
}

#[test]
fn a_focus_report_leaves_blocked_error_and_limited_alone() {
    let mut f = fleet();
    let files = [
        file("blocked", 1, true, 1),
        file("error", 2, true, 2),
        file("limited", 3, true, 3),
    ];
    let mut evs = vec![super::tests::permission("blocked", START + 1)];
    let mut fail = super::tests::ev("error", START + 1, "StopFailure");
    fail.error = Some("server_error".to_owned());
    evs.push(fail);
    let mut s = snap(START + 2, &files, evs);
    s.transcripts
        .insert("limited".to_owned(), quota(START + 1, u64::MAX));
    f.update(&s);
    let before: Vec<Activity> = f
        .view(START + 2)
        .ships
        .into_iter()
        .map(|x| x.activity)
        .collect();
    let mut s = snap(START + 3, &files, vec![]);
    s.focused.extend([1, 2, 3]);
    f.update(&s);
    f.visit("blocked", START + 4);
    f.visit("error", START + 4);
    f.visit("limited", START + 4);
    let after: Vec<Activity> = f
        .view(START + 5)
        .ships
        .into_iter()
        .map(|x| x.activity)
        .collect();
    assert_eq!(after, before);
    assert!(matches!(after[0], Activity::Blocked { .. }));
    assert!(matches!(after[1], Activity::Error { .. }));
    assert!(matches!(after[2], Activity::Limited { .. }));
}

#[test]
fn a_session_whose_pid_dies_leaves_the_view_in_the_same_poll() {
    let mut f = fleet();
    let files = [file("a", 7, true, 1), file("b", 8, true, 2)];
    f.update(&snap(START + 1, &files, vec![stop("a", START + 1)]));
    let mut s = snap(START + 2, &files, vec![]);
    s.sessions.remove(0);
    s.dead.insert("a".to_owned());
    f.update(&s);
    let v = f.view(START + 2);
    let ids: Vec<&str> = v.ships.iter().map(|x| x.id.as_str()).collect();
    assert_eq!((ids, v.total), (vec!["b"], 1));
    assert!(!v.ships.iter().any(|x| x.activity.needs_attention()));
    let b_before = activity(&f, "b", START + 2);
    f.visit("a", START + 3);
    assert_eq!(f.view(START + 3).ships.len(), 1);
    assert_eq!(f.pid_of("a"), None);
    assert_eq!(f.pid_of("b"), Some(8));
    assert_eq!(activity(&f, "b", START + 3), b_before);
}

#[test]
fn a_session_whose_file_goes_leaves_the_view_in_the_same_poll() {
    let mut f = fleet();
    let files = [file("a", 7, true, 1), file("b", 8, true, 2)];
    f.update(&snap(
        START + 1,
        &files,
        vec![super::tests::permission("a", START + 1)],
    ));
    let s = snap(START + 2, &files[1..], vec![]);
    f.update(&s);
    let v = f.view(START + 2);
    let ids: Vec<&str> = v.ships.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(ids, ["b"]);
    assert_eq!(f.pid_of("a"), None);
}

#[test]
fn limited_ships_ask_for_no_attention_beside_a_done_one() {
    let mut f = fleet();
    let files = [
        file("limited", 1, true, 1),
        file("done", 2, true, 2),
        file("limited2", 3, true, 3),
    ];
    let mut s = snap(START + 5, &files, vec![stop("done", START + 4)]);
    s.transcripts
        .insert("limited".to_owned(), quota(START + 1, u64::MAX));
    s.transcripts
        .insert("limited2".to_owned(), quota(START + 2, u64::MAX));
    f.update(&s);
    let v = f.view(START + 5);
    let need: Vec<&str> = v
        .ships
        .iter()
        .filter(|x| x.activity.needs_attention())
        .map(|x| x.id.as_str())
        .collect();
    assert_eq!(need, ["done"]);
    let limited = v
        .ships
        .iter()
        .filter(|x| matches!(x.activity, Activity::Limited { .. }))
        .count();
    assert_eq!(limited, 2);
    assert!(v.plan_limit.is_some());
}
