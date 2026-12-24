//! Tests for the usage table in the running app: `u` opens it and closes it, it takes the keys
//! while open, shows live and ended sessions, follows new totals, and switches windows.

use std::sync::Arc;

use ccworld_term::Cell;

mod racks;

use super::*;
use crate::tokens::SmallMap;
use crate::tokens::ingest::Progress;
use crate::tokens::worker::slot::SlotSender;
use crate::tokens::worker::{Feed, Snapshot};
use crate::tokens::{Counts, History, Label, SessionHistory, Tally};

/// The first second of the hour the app's clock is in.
const HOUR_S: u64 = START / 1000 / 3600 * 3600;

fn text(frame: &Frame) -> String {
    let mut out = String::new();
    for row in 0..frame.rows() {
        for col in 0..frame.cols() {
            if let Some(Cell::Glyph { ch, .. } | Cell::Scaled { ch, .. }) = frame.get(col, row) {
                out.push(ch);
            }
        }
        out.push('\n');
    }
    out
}

fn last(term: &Term) -> String {
    text(term.fake.frames.last().unwrap())
}

/// The totals of sessions `(id, name, output)`, each with its output in the previous hour.
pub(super) fn history(sessions: &[(&str, &str, u64)]) -> History {
    let mut h = History::default();
    for (id, name, output) in sessions {
        let tally = Tally {
            counts: Counts {
                output: *output,
                ..Counts::default()
            },
            ..Tally::default()
        };
        h.sessions.insert(
            (*id).to_owned(),
            SessionHistory {
                label: Label {
                    name: (*name).to_owned(),
                    folder: "work".to_owned(),
                    keeper: false,
                },
                hours: [(HOUR_S - 3600, tally)].into(),
                days: SmallMap::new(),
                ..SessionHistory::default()
            },
        );
    }
    h
}

pub(super) fn snapshot(history: History, progress: Progress) -> Snapshot {
    Snapshot {
        history: Arc::new(history),
        progress,
        earliest_s: Some(HOUR_S - 3600),
    }
}

/// An app with sessions `a` (pid 11) and `b` (pid 12) live, and a feed to send snapshots to.
pub(super) fn fixture(name: &str) -> (Rig, App, SlotSender<Snapshot>) {
    let r = rig(name);
    r.session(11, "a");
    r.session(12, "b");
    r.hooks();
    let (send, feed) = Feed::from_sender();
    let app = r.app().with_tokens(feed);
    (r, app, send)
}

fn press(app: &mut App, term: &mut Term, keys: &[Key]) {
    for key in keys {
        app.handle(&Input::Key(*key), term, START);
    }
}

#[test]
fn u_opens_the_table_and_u_or_esc_closes_it() {
    let (r, mut app, send) = fixture("use-open");
    let (mut src, mut term) = (r.sources(), r.term());
    send.send(snapshot(
        history(&[("a", "api", 5_000), ("gone", "old", 700)]),
        Progress::Ready,
    ))
    .unwrap();
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(!last(&term).contains("Token usage"));
    press(&mut app, &mut term, &[Key::Char('u')]);
    assert!(app.usage_open());
    app.tick(&mut src, &mut term, START).unwrap();
    let shown = last(&term);
    assert!(shown.contains("Token usage · last 5h"), "{shown}");
    // The fleet's own name for a live session is shown, not the history's.
    assert!(shown.contains("› a · work"), "{shown}");
    assert!(shown.contains("old · work"), "{shown}");
    press(&mut app, &mut term, &[Key::Char('u')]);
    assert!(!app.usage_open());
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(!last(&term).contains("Token usage"));
    press(&mut app, &mut term, &[Key::Char('u'), Key::Esc]);
    assert!(!app.usage_open());
}

#[test]
fn live_and_ended_sessions_are_told_apart_and_a_live_name_is_the_fleets() {
    let (r, mut app, send) = fixture("use-live");
    let (mut src, mut term) = (r.sources(), r.term());
    send.send(snapshot(
        history(&[("a", "", 5_000), ("gone", "old", 700)]),
        Progress::Ready,
    ))
    .unwrap();
    app.tick(&mut src, &mut term, START).unwrap();
    press(&mut app, &mut term, &[Key::Char('u')]);
    app.tick(&mut src, &mut term, START).unwrap();
    let shown = last(&term);
    let a = shown
        .lines()
        .find(|l| l.contains("live"))
        .expect("a live row");
    // The history has no name for `a`; the fleet's own name for it, its folder `a`, is shown.
    assert!(a.contains("› a · work"), "{a}");
    assert!(a.contains("5.0k"), "{a}");
    let gone = shown
        .lines()
        .find(|l| l.contains("ended"))
        .expect("an ended row");
    assert!(
        gone.contains("old · work") && gone.contains("700"),
        "{gone}"
    );
}

#[test]
fn the_table_follows_new_totals_while_it_is_open() {
    let (r, mut app, send) = fixture("use-follow");
    let (mut src, mut term) = (r.sources(), r.term());
    send.send(snapshot(
        history(&[("a", "api", 5_000)]),
        Progress::Reading { done: 1, found: 4 },
    ))
    .unwrap();
    app.tick(&mut src, &mut term, START).unwrap();
    press(&mut app, &mut term, &[Key::Char('u')]);
    app.tick(&mut src, &mut term, START).unwrap();
    let shown = last(&term);
    assert!(
        shown.contains("reading 1 of 4 files, incomplete"),
        "{shown}"
    );
    assert!(shown.contains("5.0k") && !shown.contains("12k"), "{shown}");
    send.send(snapshot(history(&[("a", "api", 12_345)]), Progress::Ready))
        .unwrap();
    app.tick(&mut src, &mut term, START).unwrap();
    let shown = last(&term);
    assert!(shown.contains("12k") && !shown.contains("5.0k"), "{shown}");
    assert!(!shown.contains("incomplete"), "{shown}");
}

#[test]
fn with_no_totals_the_table_says_nothing_is_recorded() {
    let r = rig("use-none");
    r.session(11, "a");
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    press(&mut app, &mut term, &[Key::Char('u')]);
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(last(&term).contains("No token usage recorded yet."));
}

#[test]
fn before_the_first_snapshot_a_running_worker_is_reading() {
    let (r, mut app, _send) = fixture("use-first");
    let (mut src, mut term) = (r.sources(), r.term());
    press(&mut app, &mut term, &[Key::Char('u')]);
    app.tick(&mut src, &mut term, START).unwrap();
    let shown = last(&term);
    assert!(shown.contains("reading transcripts, incomplete"), "{shown}");
    assert!(
        shown.contains("Reading transcripts: no usage found so far."),
        "{shown}"
    );
}

#[test]
fn the_range_keys_work_the_table_out_again_and_say_how_far_back_the_data_goes() {
    let (r, mut app, send) = fixture("use-range");
    let (mut src, mut term) = (r.sources(), r.term());
    // Output in the hour before this one, so the history is an hour long.
    send.send(snapshot(history(&[("a", "api", 5_000)]), Progress::Ready))
        .unwrap();
    app.tick(&mut src, &mut term, START).unwrap();
    press(&mut app, &mut term, &[Key::Char('u')]);
    app.tick(&mut src, &mut term, START).unwrap();
    let shown = last(&term);
    assert!(shown.contains("last 5h · data from 14 Nov"), "{shown}");
    assert!(shown.contains("5.0k"), "{shown}");
    // One hour back reaches no further than the history does.
    press(&mut app, &mut term, &[Key::Char('['); 4]);
    app.tick(&mut src, &mut term, START).unwrap();
    let shown = last(&term);
    assert!(
        shown.contains("last 1h") && shown.contains("5.0k"),
        "{shown}"
    );
    assert!(!shown.contains("data from"), "{shown}");
    press(&mut app, &mut term, &[Key::Char(']'); 3]);
    app.tick(&mut src, &mut term, START).unwrap();
    let shown = last(&term);
    assert!(shown.contains("last 4h · data from 14 Nov"), "{shown}");
    // All of it is never short.
    press(&mut app, &mut term, &[Key::Char(']'); 40]);
    app.tick(&mut src, &mut term, START).unwrap();
    let shown = last(&term);
    assert!(
        shown.contains("all time") && !shown.contains("data from"),
        "{shown}"
    );
}

#[test]
fn enter_switches_to_a_live_session_and_leaves_an_ended_one_with_a_reason() {
    let (r, mut app, send) = fixture("use-enter");
    let (mut src, mut term) = (r.sources(), r.term());
    send.send(snapshot(
        history(&[("a", "api", 5_000), ("gone", "old", 700)]),
        Progress::Ready,
    ))
    .unwrap();
    app.tick(&mut src, &mut term, START).unwrap();
    press(&mut app, &mut term, &[Key::Char('u'), Key::Enter]);
    assert_eq!(term.fake.switches, [11]);
    assert!(app.usage_open(), "the table stays open");
    press(&mut app, &mut term, &[Key::Char('j'), Key::Enter]);
    assert_eq!(term.fake.switches, [11], "an ended session has no window");
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(last(&term).contains("old · work has ended: there is no window to go to"));
}

#[test]
fn while_the_table_is_open_the_map_keys_do_nothing() {
    let (r, mut app, send) = fixture("use-keys");
    let (mut src, mut term) = (r.sources(), r.term());
    send.send(snapshot(history(&[("a", "api", 5_000)]), Progress::Ready))
        .unwrap();
    app.tick(&mut src, &mut term, START).unwrap();
    press(&mut app, &mut term, &[Key::Char('u')]);
    press(
        &mut app,
        &mut term,
        &[Key::Char('s'), Key::Char('L'), Key::Char('r'), Key::Tab],
    );
    assert!(!app.settings_open());
    assert!(app.usage_open());
    assert!(!app.quit_requested());
    press(&mut app, &mut term, &[Key::CtrlC]);
    assert!(app.quit_requested(), "Ctrl-C still quits");
}

#[test]
fn in_a_window_too_small_u_opens_nothing_and_no_box_is_drawn_when_it_shrinks() {
    let (r, mut app, send) = fixture("use-small");
    let (mut src, mut term) = (r.sources(), r.term());
    send.send(snapshot(history(&[("a", "api", 5_000)]), Progress::Ready))
        .unwrap();
    term.fake.size = (100, 30);
    app.tick(&mut src, &mut term, START).unwrap();
    press(&mut app, &mut term, &[Key::Char('u')]);
    assert!(!app.usage_open());
    term.fake.size = (200, 40);
    press(&mut app, &mut term, &[Key::Char('u')]);
    assert!(app.usage_open());
    term.fake.size = (100, 30);
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(!last(&term).contains("Token usage"));
    assert!(app.usage_open(), "it is still open when the window grows");
}

#[test]
fn d_shows_the_chosen_sessions_hours_which_follow_new_totals_and_esc_goes_back() {
    let (r, mut app, send) = fixture("use-hours");
    let (mut src, mut term) = (r.sources(), r.term());
    send.send(snapshot(
        history(&[("a", "api", 5_000), ("gone", "old", 700)]),
        Progress::Ready,
    ))
    .unwrap();
    app.tick(&mut src, &mut term, START).unwrap();
    press(&mut app, &mut term, &[Key::Char('u'), Key::Char('d')]);
    app.tick(&mut src, &mut term, START).unwrap();
    let shown = last(&term);
    assert!(
        shown.contains("Token usage · a · work · last 5h · by hour"),
        "{shown}"
    );
    assert!(shown.contains("Period"), "{shown}");
    assert!(
        !shown.contains("old · work"),
        "only the chosen session: {shown}"
    );
    let rows: Vec<&str> = shown.lines().filter(|l| l.contains("5.0k")).collect();
    assert_eq!(rows.len(), 2, "its one hour and the total: {shown}");
    send.send(snapshot(
        history(&[("a", "api", 9_000), ("gone", "old", 700)]),
        Progress::Ready,
    ))
    .unwrap();
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(last(&term).contains("9.0k"), "{}", last(&term));
    press(&mut app, &mut term, &[Key::Char(']')]);
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(last(&term).contains("last 6h · by hour"), "{}", last(&term));
    press(&mut app, &mut term, &[Key::Esc]);
    app.tick(&mut src, &mut term, START).unwrap();
    let back = last(&term);
    assert!(
        back.contains("last 6h") && !back.contains("by hour"),
        "{back}"
    );
    assert!(
        back.contains("› a · work") && back.contains("Session"),
        "{back}"
    );
}
