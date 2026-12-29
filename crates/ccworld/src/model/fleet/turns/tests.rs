//! Tests for the size of a finished turn, through the fleet.

use super::super::tests::{START, ev, file, fleet, snap, stop};
use super::*;
use crate::claude::sessions::SessionFile;
use crate::events::EventLine;
use crate::model::clash::KEPT_FILES;

fn edit(ts_ms: u64, file: u64) -> EventLine {
    EventLine {
        tool: Some("Edit".to_owned()),
        file: Some(file),
        ..ev("a", ts_ms, "PostToolUse")
    }
}

fn files() -> Vec<SessionFile> {
    vec![file("a", 1, true, 1)]
}

/// The size told of session `a` after `events`, all in one poll.
fn size_after(events: Vec<EventLine>) -> Option<TurnSize> {
    let mut f = fleet();
    f.update(&snap(START + 100, &files(), events));
    f.view(START + 100).turns.remove("a")
}

fn prompt(ts_ms: u64) -> EventLine {
    ev("a", ts_ms, "UserPromptSubmit")
}

#[test]
fn a_finished_turn_says_how_long_it_took_and_how_many_files_it_edited() {
    let events = vec![
        prompt(START + 1),
        // One before the turn is not the turn's, and a file edited twice is one.
        edit(START, 7),
        edit(START + 2, 8),
        edit(START + 3, 8),
        edit(START + 4, 9),
        stop("a", START + 61),
    ];
    let size = TurnSize {
        took_ms: 60,
        files: 2,
        more: false,
    };
    assert_eq!(size_after(events), Some(size));
}

#[test]
fn nothing_is_told_that_is_not_known() {
    // No prompt was seen: the start is not known, so neither part is.
    assert_eq!(
        size_after(vec![edit(START + 2, 8), stop("a", START + 9)]),
        None
    );
    // No edit was seen, which does not say that none was made.
    let got = size_after(vec![prompt(START + 1), stop("a", START + 9)]);
    assert_eq!(got.map(|s| (s.took_ms, s.files)), Some((8, 0)));
    // A turn still running, and one that ended at no told time, have no size.
    assert_eq!(size_after(vec![prompt(START + 1)]), None);
    let idle = EventLine {
        note: Some("idle_prompt".to_owned()),
        ..ev("a", START + 9, "Notification")
    };
    assert_eq!(size_after(vec![prompt(START + 1), idle]), None);
}

#[test]
fn a_later_end_without_a_prompt_does_not_carry_the_earlier_turns_size() {
    let events = vec![
        prompt(START + 1),
        stop("a", START + 9),
        stop("a", START + 50),
    ];
    assert_eq!(size_after(events), None);
}

#[test]
fn more_files_than_are_remembered_are_told_as_at_least_that_many() {
    let kept = KEPT_FILES as u64;
    let mut events = vec![prompt(START)];
    events.extend((0..=kept).map(|n| edit(START + 1 + n, 100 + n)));
    events.push(stop("a", START + 90));
    let size = size_after(events).unwrap();
    assert_eq!(
        (size.files, size.more),
        (u32::try_from(KEPT_FILES).unwrap(), true)
    );
}
