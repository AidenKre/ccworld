use std::collections::BTreeMap;
use std::path::PathBuf;

use super::*;
use crate::claude::sessions::SessionStatus;
use crate::claude::transcript::{ApiError, QuotaHit};
use crate::model::types::{Activity, BlockReason};

pub(super) const START: u64 = 100_000_000;

pub(super) fn file(id: &str, pid: u32, busy: bool, started: u64) -> SessionFile {
    SessionFile {
        pid,
        session_id: id.to_owned(),
        cwd: PathBuf::from(format!("/srv/{id}")),
        name: None,
        name_source: None,
        status: Some(if busy {
            SessionStatus::Busy
        } else {
            SessionStatus::Idle
        }),
        started_at_ms: Some(started),
        status_updated_at_ms: None,
    }
}

pub(super) fn ev(id: &str, ts_ms: u64, event: &str) -> EventLine {
    EventLine {
        ts_ms,
        event: event.into(),
        session_id: id.to_owned(),
        ..EventLine::default()
    }
}

pub(super) fn permission(id: &str, ts_ms: u64) -> EventLine {
    EventLine {
        tool: Some("Bash".to_owned()),
        detail: Some("ls".to_owned()),
        ..ev(id, ts_ms, "PermissionRequest")
    }
}

pub(super) fn stop(id: &str, ts_ms: u64) -> EventLine {
    ev(id, ts_ms, "Stop")
}

pub(super) fn snap(now_ms: u64, files: &[SessionFile], events: Vec<EventLine>) -> Snapshot {
    Snapshot {
        now_ms,
        sessions: files.to_vec(),
        events,
        ..Snapshot::default()
    }
}

pub(super) fn output(samples: &[(u64, u64)]) -> TranscriptFacts {
    TranscriptFacts {
        output: samples.to_vec(),
        rate_samples: samples.to_vec(),
        ..TranscriptFacts::default()
    }
}

pub(super) fn quota(ts_ms: u64, resets_at_s: u64) -> TranscriptFacts {
    TranscriptFacts {
        api_error: Some(ApiError {
            ts_ms,
            kind: "rate_limit".to_owned(),
            quota: Some(QuotaHit {
                window: "five_hour".to_owned(),
                resets_at_s,
                hit_ms: ts_ms,
            }),
        }),
        ..TranscriptFacts::default()
    }
}

pub(super) fn fleet() -> Fleet {
    Fleet::new(BTreeMap::new(), START)
}

pub(super) fn activity(f: &Fleet, id: &str, now_ms: u64) -> Activity {
    let v = f.view(now_ms);
    v.ships.into_iter().find(|s| s.id == id).unwrap().activity
}

#[test]
fn a_dead_pid_is_absent_and_a_quiet_file_follows_its_status() {
    let mut f = fleet();
    let mut s = snap(
        START,
        &[file("busy", 1, true, 1), file("idle", 2, false, 2)],
        vec![],
    );
    s.dead.insert("dead".to_owned());
    f.update(&s);
    let v = f.view(START);
    assert_eq!(v.total, 2);
    assert_eq!(f.live_ids(), ["busy", "idle"]);
    assert_eq!(v.ships[0].activity, Activity::Working);
    assert_eq!(v.ships[1].activity, Activity::Anchored { since_ms: START });
    assert_eq!(f.pid_of("dead"), None);
}

#[test]
fn events_for_an_unknown_id_apply_once_its_file_appears() {
    let mut f = fleet();
    let out = f.update(&snap(START, &[], vec![permission("a", START)]));
    assert_eq!(out, []);
    let a = file("a", 1, true, 1);
    let out = f.update(&snap(START + 1, &[a], vec![]));
    assert_eq!(out.len(), 1);
    assert!(f.pending.is_empty());
    assert!(matches!(activity(&f, "a", START), Activity::Blocked { .. }));
}

#[test]
fn waiting_events_expire_at_ten_minutes() {
    for (age, blocked) in [(PENDING_MS - 1, true), (PENDING_MS, false)] {
        let mut f = fleet();
        f.update(&snap(START, &[], vec![permission("a", START)]));
        f.update(&snap(START + age, &[file("a", 1, true, 1)], vec![]));
        let got = matches!(activity(&f, "a", START + age), Activity::Blocked { .. });
        assert_eq!(got, blocked, "age {age}");
    }
}

#[test]
fn the_201st_waiting_event_drops_the_oldest() {
    let mut f = fleet();
    let evs: Vec<EventLine> = (0..=200).map(|i| ev("a", START + i, "Other")).collect();
    f.update(&snap(START + 200, &[], evs));
    let q = &f.pending["a"];
    assert_eq!(q.len(), PENDING_PER_ID);
    assert_eq!(q.front().unwrap().ts_ms, START + 1);
}

#[test]
fn the_257th_unknown_id_drops_the_quietest() {
    let mut f = fleet();
    let ids: Vec<String> = (0..=256).map(|i| format!("u{i:03}")).collect();
    let mut evs: Vec<EventLine> = ids
        .iter()
        .zip(1..)
        .map(|(id, i)| ev(id, START + i, "Other"))
        .collect();
    // The first id's newest event is recent, so the second is the quietest.
    evs.push(ev("u000", START + 1000, "Other"));
    f.update(&snap(START + 1000, &[], evs));
    assert_eq!(f.pending.len(), PENDING_IDS);
    assert!(f.pending.contains_key("u000"));
    assert!(!f.pending.contains_key("u001"));
    assert!(f.pending.contains_key("u256"));
}

#[test]
fn waiting_events_of_a_dead_session_are_dropped() {
    let mut f = fleet();
    f.update(&snap(START, &[], vec![permission("a", START)]));
    let mut s = snap(START + 1, &[], vec![ev("a", START + 1, "Other")]);
    s.dead.insert("a".to_owned());
    f.update(&s);
    assert!(f.pending.is_empty());
}

#[test]
fn a_block_is_one_transition_and_shows_what_it_waits_on() {
    let mut f = fleet();
    let a = file("a", 1, true, 1);
    f.update(&snap(START, std::slice::from_ref(&a), vec![]));
    let out = f.update(&snap(START + 5, &[a], vec![permission("a", START + 5)]));
    let want = Transition::Blocked {
        id: "a".to_owned(),
        reason: BlockReason::Permission {
            tool: "Bash".to_owned(),
        },
        since_ms: START + 5,
    };
    assert_eq!(out, [want]);
    let ship = &f.view(START + 5).ships[0];
    assert!(matches!(ship.activity, Activity::Blocked { .. }));
    assert_eq!(ship.doing.as_deref(), Some("Bash: ls"));
    assert!(ship.hooks_seen);
}

#[test]
fn transitions_of_several_sessions_come_in_time_order() {
    let mut f = fleet();
    let files = [file("a", 1, true, 1), file("b", 2, true, 2)];
    f.update(&snap(START, &files, vec![]));
    let evs = vec![permission("b", START + 3), permission("a", START + 7)];
    let out = f.update(&snap(START + 9, &files, evs));
    let ids: Vec<u64> = out.iter().map(Transition::since_ms).collect();
    assert_eq!(ids, [START + 3, START + 7]);
}

#[test]
fn focus_and_visit_anchor_a_done_session() {
    let mut f = fleet();
    let files = [
        file("a", 1, true, 1),
        file("b", 2, true, 2),
        file("c", 3, true, 3),
    ];
    let evs = vec![
        stop("a", START + 1),
        stop("b", START + 1),
        stop("c", START + 1),
    ];
    f.update(&snap(START + 2, &files, evs));
    let mut s = snap(START + 3, &files, vec![]);
    s.focused.insert(1);
    f.update(&s);
    f.visit("b", START + 4);
    f.visit("gone", START + 4);
    assert_eq!(
        activity(&f, "a", START + 5),
        Activity::Anchored {
            since_ms: START + 3
        }
    );
    assert_eq!(
        activity(&f, "b", START + 5),
        Activity::Anchored {
            since_ms: START + 4
        }
    );
    assert_eq!(
        activity(&f, "c", START + 5),
        Activity::Done {
            since_ms: START + 1
        }
    );
}

#[test]
fn replayed_old_turn_ends_do_not_ask_for_attention() {
    let min = 60_000;
    let cases = [
        (
            START - 31 * min,
            Activity::Anchored {
                since_ms: START - 31 * min,
            },
        ),
        (
            START - 29 * min,
            Activity::Done {
                since_ms: START - 29 * min,
            },
        ),
        (
            START + 1,
            Activity::Done {
                since_ms: START + 1,
            },
        ),
    ];
    for (ts, want) in cases {
        let mut f = fleet();
        let a = file("a", 1, true, 1);
        f.update(&snap(START, &[a], vec![stop("a", ts)]));
        assert_eq!(activity(&f, "a", START), want, "stop at {ts}");
    }
}

fn clear_start(id: &str, ts_ms: u64, source: &str) -> EventLine {
    EventLine {
        source: Some(source.to_owned()),
        ..ev(id, ts_ms, "SessionStart")
    }
}

#[test]
fn clear_carries_a_rename_to_the_new_id() {
    let custom = BTreeMap::from([("A".to_owned(), "mine".to_owned())]);
    let mut f = Fleet::new(custom, START);
    f.update(&snap(START, &[file("A", 7, false, 1)], vec![]));
    let evs = vec![clear_start("B", START + 1, "clear")];
    f.update(&snap(START + 2, &[file("B", 7, false, 1)], evs));
    assert_eq!(f.take_carried(), [("A".to_owned(), "B".to_owned())]);
    assert_eq!(f.take_carried(), []);
    assert_eq!(f.name_of("B").as_deref(), Some("mine"));
    assert_eq!(f.view(START + 2).ships[0].name, "mine");
}

#[test]
fn a_process_taking_a_new_id_is_reported_once_with_or_without_a_rename() {
    let mut f = Fleet::new(BTreeMap::new(), START);
    f.update(&snap(START, &[file("A", 7, false, 1)], vec![]));
    assert_eq!(f.take_restarted(), []);
    f.update(&snap(START + 1, &[file("B", 7, false, 1)], vec![]));
    assert_eq!(f.take_restarted(), [("A".to_owned(), "B".to_owned())]);
    assert_eq!(f.take_restarted(), []);
}

#[test]
fn a_resume_seen_before_the_new_file_still_carries() {
    let custom = BTreeMap::from([("A".to_owned(), "mine".to_owned())]);
    let mut f = Fleet::new(custom, START);
    f.update(&snap(START, &[file("A", 7, false, 1)], vec![]));
    f.update(&snap(
        START + 1,
        &[file("A", 7, false, 1)],
        vec![clear_start("B", START + 1, "resume")],
    ));
    f.update(&snap(START + 2, &[file("B", 7, false, 1)], vec![]));
    assert_eq!(f.take_carried(), [("A".to_owned(), "B".to_owned())]);
}

#[test]
fn a_new_file_seen_before_the_clear_still_carries() {
    let custom = BTreeMap::from([("A".to_owned(), "mine".to_owned())]);
    let mut f = Fleet::new(custom, START);
    f.update(&snap(START, &[file("A", 7, false, 1)], vec![]));
    f.update(&snap(START + 1, &[file("B", 7, false, 1)], vec![]));
    f.update(&snap(
        START + 2,
        &[file("B", 7, false, 1)],
        vec![clear_start("B", START + 1, "clear")],
    ));
    assert_eq!(f.take_carried(), [("A".to_owned(), "B".to_owned())]);
}

#[test]
fn no_carry_without_a_clear_or_over_an_existing_rename() {
    let custom = BTreeMap::from([
        ("A".to_owned(), "a".to_owned()),
        ("C".to_owned(), "c".to_owned()),
        ("D".to_owned(), "d".to_owned()),
    ]);
    let mut f = Fleet::new(custom, START);
    f.update(&snap(
        START,
        &[file("A", 7, false, 1), file("C", 8, false, 1)],
        vec![],
    ));
    let evs = vec![
        clear_start("B", START + 1, "startup"),
        clear_start("D", START + 1, "clear"),
    ];
    f.update(&snap(
        START + 2,
        &[file("B", 7, false, 1), file("D", 8, false, 1)],
        evs,
    ));
    assert_eq!(f.take_carried(), []);
    assert_eq!(f.name_of("B").as_deref(), Some("B"));
    assert_eq!(f.name_of("D").as_deref(), Some("d"));
    f.set_custom("D", None);
    assert_eq!(f.name_of("D").as_deref(), Some("D"));
    f.set_custom("B", Some("bee".to_owned()));
    assert_eq!(f.name_of("B").as_deref(), Some("bee"));
}

#[test]
fn a_process_that_ends_forgets_its_earlier_id() {
    let mut f = fleet();
    f.update(&snap(START, &[file("A", 7, false, 1)], vec![]));
    f.update(&snap(START + 1, &[file("B", 7, false, 1)], vec![]));
    assert_eq!(f.previous.get(&7).map(String::as_str), Some("A"));
    f.update(&snap(START + 2, &[], vec![]));
    assert!(f.previous.is_empty() && f.trackers.is_empty());
}

#[test]
fn a_thousand_sessions_leave_nothing_behind() {
    let mut f = fleet();
    let live = file("keep", 1, true, 1);
    for i in 0..1000u32 {
        let id = format!("s{i}");
        let gone = file(&id, 10 + i, true, 2);
        let now = START + u64::from(i) * 1000;
        let mut s = snap(
            now,
            &[live.clone(), gone.clone()],
            vec![permission(&id, now)],
        );
        s.transcripts.insert(id.clone(), output(&[(now, 1)]));
        s.points.insert(id.clone(), 9);
        f.update(&s);
        let mut s = snap(
            now + 1,
            std::slice::from_ref(&live),
            vec![ev(&id, now + 1, "SessionEnd")],
        );
        s.dead.insert(gone.session_id);
        f.update(&s);
    }
    assert_eq!(f.trackers.len(), 1);
    assert!(f.facts.is_empty() && f.points.is_empty() && f.pending.is_empty());
    assert!(f.files.len() == 1 && f.previous.is_empty());
}

#[test]
fn a_ships_cwd_and_name_are_cleaned_for_display() {
    let mut f = fleet();
    let mut a = file("a", 1, true, 1);
    a.cwd = PathBuf::from("/w/\u{1b}[31mdir\u{301}");
    f.update(&snap(START, &[a], vec![]));
    let ship = f.view(START).ships.remove(0);
    assert_eq!(ship.cwd, PathBuf::from("/w/[31mdir"));
    assert_eq!(ship.name, "[31mdir");
}

#[test]
fn a_session_whose_pid_dies_leaves_in_that_same_update() {
    let mut f = fleet();
    let files = [file("a", 1, true, 1), file("b", 2, true, 2)];
    f.update(&snap(START, &files, vec![]));
    let mut s = snap(START + 1, &files, vec![]);
    s.sessions.remove(0);
    s.dead.insert("a".to_owned());
    f.update(&s);
    assert_eq!(f.live_ids(), ["b"]);
    let v = f.view(START + 1);
    assert_eq!(v.total, 1);
    assert!(v.ships.iter().all(|ship| ship.id != "a"));
    assert_eq!(f.pid_of("a"), None);
}

#[test]
fn focus_and_visit_leave_an_errored_session_errored() {
    let mut f = fleet();
    let a = file("a", 1, true, 1);
    let failed = EventLine {
        error: Some("overloaded".to_owned()),
        ..ev("a", START + 1, "StopFailure")
    };
    f.update(&snap(START + 2, std::slice::from_ref(&a), vec![failed]));
    let mut s = snap(START + 3, std::slice::from_ref(&a), vec![]);
    s.focused.insert(1);
    f.update(&s);
    f.visit("a", START + 4);
    let want = Activity::Error {
        message: "overloaded".to_owned(),
        since_ms: START + 1,
    };
    assert_eq!(activity(&f, "a", START + 5), want);
}

#[test]
fn a_turn_that_ends_after_the_clock_stepped_back_still_asks_for_attention() {
    // Hunt seed 8237419066835: the wall clock steps back 45 minutes after the start, then a
    // turn ends. That end is live, not replayed (R17), and a later step forward keeps it.
    let min = 60_000;
    let back = START - 45 * min;
    let a = file("a", 1, true, 1);
    let mut f = fleet();
    f.update(&snap(START, std::slice::from_ref(&a), vec![]));
    f.update(&snap(back, std::slice::from_ref(&a), vec![stop("a", back)]));
    let done = Activity::Done { since_ms: back };
    assert_eq!(activity(&f, "a", back), done);
    f.update(&snap(START + min, &[a], vec![]));
    assert_eq!(activity(&f, "a", START + min), done);
}

#[test]
fn a_session_found_later_settles_only_turns_older_than_the_cutoff() {
    // R17 for a session whose events are first read after the start: a turn that ended more
    // than 30 minutes before both the start and now is at anchor, a newer one asks; after the
    // clock stepped back, "now" is the earlier of the two.
    let min = 60_000;
    let cases = [
        (START + 60 * min, START - 31 * min, false),
        (START + 60 * min, START, true),
        (START - 45 * min, START - 76 * min, false),
        (START - 45 * min, START - 74 * min, true),
    ];
    for (now, ts, asks) in cases {
        let mut f = fleet();
        f.update(&snap(START, &[], vec![]));
        let a = file("a", 1, true, 1);
        f.update(&snap(now, &[a], vec![stop("a", ts)]));
        let want = if asks {
            Activity::Done { since_ms: ts }
        } else {
            Activity::Anchored { since_ms: ts }
        };
        assert_eq!(activity(&f, "a", now), want, "now {now}, stop at {ts}");
    }
}
