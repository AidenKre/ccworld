//! Tests for clashes, through the fleet that keeps them.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::{CLASH_MS, Edit, KEPT_FILES, NAME_BYTES, keep, short};
use crate::claude::sessions::{SessionFile, SessionStatus};
use crate::events::EventLine;
use crate::model::fleet::Fleet;
use crate::model::types::{Clash, Snapshot};

const START: u64 = 100_000_000;
const MIN: u64 = 60_000;

fn file(id: &str, pid: u32) -> SessionFile {
    SessionFile {
        pid,
        session_id: id.to_owned(),
        cwd: PathBuf::from(format!("/srv/{id}")),
        name: None,
        name_source: None,
        status: Some(SessionStatus::Busy),
        started_at_ms: Some(u64::from(pid)),
        status_updated_at_ms: None,
    }
}

/// Session `id` edited the file hashed `file` at place `place`, named `name`, at `ts_ms`.
fn edit(id: &str, ts_ms: u64, file: u64, place: u64, name: &str) -> EventLine {
    EventLine {
        ts_ms,
        event: "PostToolUse".into(),
        session_id: id.to_owned(),
        tool: Some("Edit".to_owned()),
        detail: Some(name.to_owned()),
        file: Some(file),
        place: (place != 0).then_some(place),
        ..EventLine::default()
    }
}

/// The fleet of `ids`, whose pids count from 1, after one poll of `events` at `now_ms`.
struct World {
    fleet: Fleet,
    files: Vec<SessionFile>,
    keeper: Option<u32>,
}

impl World {
    fn new(ids: &[&str]) -> World {
        World {
            fleet: Fleet::new(BTreeMap::new(), START),
            files: (1..).zip(ids).map(|(pid, id)| file(id, pid)).collect(),
            keeper: None,
        }
    }

    fn poll(&mut self, now_ms: u64, events: Vec<EventLine>) -> BTreeMap<String, Clash> {
        self.fleet.update(&Snapshot {
            now_ms,
            sessions: self.files.clone(),
            events,
            keeper: self.keeper,
            ..Snapshot::default()
        });
        self.fleet.view(now_ms).clashes
    }
}

fn told(clashes: &BTreeMap<String, Clash>) -> Vec<(&str, &str, bool)> {
    clashes
        .iter()
        .map(|(id, c)| (id.as_str(), c.other.as_str(), c.weak))
        .collect()
}

#[test]
fn two_sessions_on_one_file_are_both_told_and_a_third_is_not() {
    let mut w = World::new(&["a", "b", "c"]);
    let got = w.poll(
        START + 5 * MIN,
        vec![
            edit("a", START, 1, 9, "routes.rs"),
            edit("b", START + MIN, 1, 9, "routes.rs"),
            edit("c", START, 2, 8, "other.rs"),
        ],
    );
    assert_eq!(told(&got), [("a", "b", false), ("b", "a", false)]);
    assert_eq!(
        got["a"],
        Clash {
            other: "b".to_owned(),
            file: "routes.rs".to_owned(),
            at_ms: START + MIN,
            until_ms: START + CLASH_MS,
            weak: false,
            tangle: 0,
        }
    );
    assert_eq!(got["b"].at_ms, START);
}

#[test]
fn one_session_editing_twice_is_no_clash() {
    let mut w = World::new(&["a", "b"]);
    let got = w.poll(
        START,
        vec![edit("a", START, 1, 9, "x"), edit("a", START, 1, 9, "x")],
    );
    assert!(got.is_empty());
}

#[test]
fn a_subagents_edit_counts_for_its_session() {
    let mut w = World::new(&["a", "b"]);
    let sub = EventLine {
        agent_id: Some("ag1".to_owned()),
        ..edit("b", START, 1, 0, "x")
    };
    let got = w.poll(START, vec![edit("a", START, 1, 0, "x"), sub]);
    assert_eq!(told(&got), [("a", "b", false), ("b", "a", false)]);
}

#[test]
fn a_later_poll_brings_the_clash_and_the_thirty_minutes_end_it() {
    let mut w = World::new(&["a", "b"]);
    assert!(w.poll(START, vec![edit("a", START, 1, 0, "x")]).is_empty());
    let later = START + 10 * MIN;
    let got = w.poll(later, vec![edit("b", later, 1, 0, "x")]);
    assert_eq!(told(&got).len(), 2);
    let end = START + CLASH_MS;
    assert_eq!(w.poll(end - 1, vec![]).len(), 2);
    assert!(w.fleet.view(end).clashes.is_empty(), "seen without a poll");
    assert!(w.poll(end, vec![]).is_empty());
}

#[test]
fn an_edit_already_thirty_minutes_old_clashes_with_nothing() {
    let mut w = World::new(&["a", "b"]);
    let now = START + CLASH_MS;
    let got = w.poll(
        now,
        vec![edit("a", START, 1, 0, "x"), edit("b", now, 1, 0, "x")],
    );
    assert!(got.is_empty());
}

#[test]
fn when_one_clash_runs_out_the_next_is_named() {
    let mut w = World::new(&["a", "b", "c"]);
    let got = w.poll(
        START + 10 * MIN,
        vec![
            edit("a", START, 1, 0, "old"),
            edit("c", START + MIN, 2, 0, "new"),
            edit("b", START + 2 * MIN, 1, 0, "old"),
            edit("a", START + 5 * MIN, 2, 0, "new"),
        ],
    );
    assert_eq!(got["a"].other, "b", "the newest of the others' edits");
    let after = w.poll(START + CLASH_MS, vec![]);
    assert_eq!(after["a"].other, "c");
    assert!(!after.contains_key("b"));
}

#[test]
fn the_same_file_is_named_before_a_newer_one_in_another_worktree() {
    let mut w = World::new(&["a", "b", "c"]);
    let got = w.poll(
        START + 2 * MIN,
        vec![
            edit("a", START, 1, 7, "x"),
            edit("b", START, 1, 7, "x"),
            edit("c", START + MIN, 2, 7, "x"),
        ],
    );
    assert_eq!(
        told(&got),
        [("a", "b", false), ("b", "a", false), ("c", "a", true)]
    );
}

#[test]
fn lock_files_and_changelogs_clash_only_as_one_file() {
    for name in [
        "Cargo.lock",
        "package-lock.json",
        "yarn.lock",
        "pnpm-lock.yaml",
        "uv.lock",
        "poetry.lock",
        "go.sum",
        "CHANGELOG.md",
    ] {
        let mut w = World::new(&["a", "b"]);
        let weak = w.poll(
            START,
            vec![edit("a", START, 1, 7, name), edit("b", START, 2, 7, name)],
        );
        assert!(weak.is_empty(), "{name}");
        let strong = w.poll(START, vec![edit("b", START, 1, 7, name)]);
        assert_eq!(told(&strong).len(), 2, "{name}");
    }
}

#[test]
fn two_places_or_no_place_are_no_weak_clash() {
    for places in [(7, 8), (0, 0), (7, 0)] {
        let mut w = World::new(&["a", "b"]);
        let got = w.poll(
            START,
            vec![
                edit("a", START, 1, places.0, "x"),
                edit("b", START, 2, places.1, "x"),
            ],
        );
        assert!(got.is_empty(), "{places:?}");
    }
}

#[test]
fn only_the_newest_sixty_four_files_are_kept() {
    let kept = u64::try_from(KEPT_FILES).unwrap();
    let many = |n: u64| {
        (1..=n)
            .map(|f| edit("a", START + f, f, 0, "x"))
            .collect::<Vec<_>>()
    };
    let theirs = vec![edit("b", START, 1, 0, "x")];
    let mut w = World::new(&["a", "b"]);
    let mut events = many(kept);
    events.extend(theirs.clone());
    assert_eq!(w.poll(START + kept, events).len(), 2);
    let mut w = World::new(&["a", "b"]);
    let mut events = many(kept + 1);
    events.extend(theirs);
    assert!(
        w.poll(START + kept + 1, events).is_empty(),
        "the first went"
    );
}

#[test]
fn a_line_that_arrives_late_does_not_turn_the_time_back() {
    let mut w = World::new(&["a", "b"]);
    w.poll(START + MIN, vec![edit("a", START + MIN, 1, 0, "x")]);
    let got = w.poll(
        START + 2 * MIN,
        vec![edit("a", START, 1, 0, "x"), edit("b", START, 1, 0, "x")],
    );
    assert_eq!(got["b"].at_ms, START + MIN);
}

/// The number of the tangle of each session told of a clash.
fn numbers(clashes: &BTreeMap<String, Clash>) -> Vec<(String, u32)> {
    let each = clashes.iter();
    each.map(|(id, c)| (id.clone(), c.tangle)).collect()
}

fn of(told: &[(&str, u32)]) -> Vec<(String, u32)> {
    told.iter().map(|&(id, n)| (id.to_owned(), n)).collect()
}

#[test]
fn a_pair_keeps_the_number_of_its_tangle_from_poll_to_poll() {
    let mut w = World::new(&["a", "b", "c", "d"]);
    let first = vec![edit("a", START, 1, 0, "x"), edit("c", START, 1, 0, "x")];
    let got = w.poll(START, first);
    assert_eq!(numbers(&got), of(&[("a", 0), ("c", 0)]));
    let later = START + 10 * MIN;
    let second = vec![edit("b", later, 2, 0, "y"), edit("d", later, 2, 0, "y")];
    let got = w.poll(later, second);
    let both = of(&[("a", 0), ("b", 1), ("c", 0), ("d", 1)]);
    assert_eq!(numbers(&got), both);
    // Only the first pair's time is up.
    let got = w.poll(START + CLASH_MS, vec![]);
    assert_eq!(numbers(&got), of(&[("b", 1), ("d", 1)]));
}

#[test]
fn an_edit_that_changes_who_is_named_changes_no_number() {
    let ab = |at| vec![edit("a", at, 1, 0, "x"), edit("b", at, 1, 0, "x")];
    let cd = |at| vec![edit("c", at, 2, 0, "y"), edit("d", at, 2, 0, "y")];
    let bc = |at| vec![edit("b", at, 3, 0, "z"), edit("c", at, 3, 0, "z")];
    let mut w = World::new(&["a", "b", "c", "d"]);
    let got = w.poll(START, [ab(START), cd(START)].concat());
    assert_eq!(numbers(&got), of(&[("a", 0), ("b", 0), ("c", 1), ("d", 1)]));
    let one = of(&[("a", 0), ("b", 0), ("c", 0), ("d", 0)]);
    let got = w.poll(START + MIN, bc(START + MIN));
    assert_eq!(numbers(&got), one, "one clash joins the pairs");
    for step in 1..6 {
        let at = START + 2 * step * MIN;
        let got = w.poll(at, [ab(at), cd(at)].concat());
        assert_eq!((&*got["b"].other, &*got["c"].other), ("a", "d"));
        assert_eq!(numbers(&got), one, "the pairs are named at {step}");
        let got = w.poll(at + MIN, bc(at + MIN));
        assert_eq!((&*got["b"].other, &*got["c"].other), ("c", "b"));
        assert_eq!(numbers(&got), one, "the joining clash is named at {step}");
    }
}

#[test]
fn a_tangle_parts_when_the_clash_that_joined_it_is_over_though_no_panel_named_it() {
    let mut w = World::new(&["a", "b", "c", "d"]);
    let later = START + 10 * MIN;
    let edits = vec![
        edit("b", START, 3, 0, "z"),
        edit("c", START, 3, 0, "z"),
        edit("a", later, 1, 0, "x"),
        edit("b", later, 1, 0, "x"),
        edit("c", later, 2, 0, "y"),
        edit("d", later, 2, 0, "y"),
    ];
    let got = w.poll(later, edits);
    let named = [
        ("a", "b", false),
        ("b", "a", false),
        ("c", "d", false),
        ("d", "c", false),
    ];
    assert_eq!(told(&got), named);
    let one = of(&[("a", 0), ("b", 0), ("c", 0), ("d", 0)]);
    assert_eq!(numbers(&got), one);
    let end = START + CLASH_MS;
    assert_eq!(numbers(&w.poll(end - 1, vec![])), one);
    let got = w.poll(end, vec![]);
    assert_eq!(told(&got), named);
    assert_eq!(numbers(&got), of(&[("a", 0), ("b", 0), ("c", 1), ("d", 1)]));
}

#[test]
fn only_a_finished_edit_is_kept() {
    let mut w = World::new(&["a", "b"]);
    let other = EventLine {
        event: "PreToolUse".into(),
        ..edit("b", START, 1, 0, "x")
    };
    assert!(
        w.poll(START, vec![edit("a", START, 1, 0, "x"), other])
            .is_empty()
    );
}

#[test]
fn a_clash_goes_with_either_session() {
    for gone in [0, 1] {
        let mut w = World::new(&["a", "b"]);
        let both = vec![edit("a", START, 1, 0, "x"), edit("b", START, 1, 0, "x")];
        assert_eq!(w.poll(START, both).len(), 2);
        w.files.remove(gone);
        assert!(w.poll(START + 1, vec![]).is_empty());
    }
}

#[test]
fn the_keeper_never_clashes() {
    let mut w = World::new(&["a", "b"]);
    w.keeper = Some(2);
    let both = vec![edit("a", START, 1, 0, "x"), edit("b", START, 1, 0, "x")];
    assert!(w.poll(START, both).is_empty());
    w.keeper = None;
    assert_eq!(w.poll(START + 1, vec![]).len(), 2);
}

#[test]
fn a_kept_edit_is_at_most_100_bytes() {
    let long = "é".repeat(100);
    let name = short(&long);
    assert_eq!(name.len(), NAME_BYTES - 1);
    assert_eq!(&*name, format!("{}…", "é".repeat(22)));
    assert_eq!(&*short(&"a".repeat(NAME_BYTES)), "a".repeat(NAME_BYTES));
    // The name's block is rounded up to 16 bytes by the allocator.
    assert!(size_of::<Edit>() + NAME_BYTES.next_multiple_of(16) <= 100);
}

#[test]
fn no_room_is_held_past_the_kept_edits_and_an_older_line_takes_none() {
    let mut edits = Vec::new();
    for at in 1..=100 {
        keep(&mut edits, at, &edit("a", at + 10, at, 0, "x"));
        assert_eq!(edits.capacity(), edits.len());
    }
    assert_eq!(edits.len(), KEPT_FILES);
    keep(&mut edits, 500, &edit("a", 1, 500, 0, "x"));
    assert!(edits.iter().all(|e| e.file != 500));
    assert_eq!(edits.iter().map(|e| e.at_ms).min(), Some(47));
}
