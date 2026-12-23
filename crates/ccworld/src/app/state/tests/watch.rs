//! Tests for the watch as the app holds it: the offsets its times take, the names its rows
//! show and when the logbook is read again. The logbook is written by hand.

use std::cell::RefCell;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::rc::Rc;
use std::sync::Arc;

use ccworld_term::{Cell, Frame, Rgb, Style};

use super::*;
use crate::logbook::Logbook;
use crate::paths::Paths;
use crate::tokens::ingest::Progress;
use crate::tokens::worker::{Feed, Snapshot as Totals};
use crate::tokens::{History, Label, SessionHistory};

const H: u64 = 3_600_000;
/// Fri 2026-01-02 06:00 UTC, when the box is opened.
const AT: u64 = 1_767_333_600_000;
/// The clock goes back an hour at 04:00 UTC.
const TURN_S: u64 = (AT - 2 * H) / 1000;
const A: &str = "5e55a0a1-0000-4000-8000-00000000000a";
const K: &str = "5e55a0a1-0000-4000-8000-00000000000b";

/// An app over a logbook holding `lines`, with `date` in place of the real one.
fn watching(dir: &TempDir, lines: &str, date: Box<DateFn>) -> App {
    let home = dir.path().to_path_buf();
    let paths = Paths {
        claude_dir: home.join(".claude"),
        state_dir: home.join("state"),
        config_dir: home.join("config"),
        home,
    };
    fs::create_dir_all(&paths.state_dir).unwrap();
    fs::write(paths.logbook_file(), lines).unwrap();
    let mut app = app(&dir.path().join("names.json")).with_logbook(Logbook::open(&paths, AT));
    app.date = date;
    app
}

/// A line of the logbook at `at_ms`.
fn line(at_ms: u64, kind: &str, id: &str) -> String {
    format!("{{\"t\":{at_ms},\"k\":\"{kind}\",\"id\":\"{id}\"}}\n")
}

/// The text of the watch as `app` draws it.
fn screen(app: &mut App) -> String {
    let style = Style {
        fg: Rgb::new(0, 0, 0),
        bg: Rgb::new(0, 0, 0),
        bold: false,
    };
    let mut frame = Frame::new(136, 40, Cell::Glyph { ch: ' ', style });
    let view = app.fleet.view(AT);
    app.draw_watch(&mut frame, &view).unwrap();
    (0..40)
        .map(|row| {
            (0..136)
                .filter_map(|col| match frame.get(col, row) {
                    Some(Cell::Glyph { ch, .. }) => Some(ch),
                    _ => None,
                })
                .collect::<String>()
                + "\n"
        })
        .collect()
}

/// A `date` whose offset is +2 before the turn and +1 from it, noting each instant asked.
fn turning(asked: Rc<RefCell<Vec<u64>>>) -> Box<DateFn> {
    Box::new(move |args| {
        let at = args.get(1).and_then(|s| s.parse::<u64>().ok());
        asked.borrow_mut().extend(at);
        let before = at.is_some_and(|at| at < TURN_S);
        Some(if before { "+0200" } else { "+0100" }.to_owned())
    })
}

#[test]
fn each_time_takes_the_offset_in_force_then() {
    let dir = TempDir::new("app-watch-dst");
    let lines = [line(AT - 3 * H, "failed", A), line(AT - H, "finished", K)].concat();
    let mut app = watching(&dir, &lines, turning(Rc::default()));
    app.open_watch(AT);
    let shown = screen(&mut app);
    assert!(shown.contains("failed 05:00"), "{shown}");
    assert!(shown.contains("finished 06:00"), "{shown}");
}

#[test]
fn with_one_offset_over_the_span_only_its_start_and_older_times_are_asked() {
    let dir = TempDir::new("app-watch-offsets");
    let lines = [
        line(AT - 30 * H, "blocked", A),
        line(AT - 2 * H, "finished", K),
        line(AT - H, "failed", K),
    ]
    .concat();
    let asked = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&asked);
    let date: Box<DateFn> = Box::new(move |args| {
        seen.borrow_mut()
            .extend(args.get(1).and_then(|s| s.parse::<u64>().ok()));
        Some("+0100".to_owned())
    });
    let mut app = watching(&dir, &lines, date);
    app.open_watch(AT);
    let asked_once = [AT / 1000 - 12 * 3600, AT / 1000 - 30 * 3600];
    assert_eq!(*asked.borrow(), asked_once);
    assert!(screen(&mut app).contains("waiting since Thu 01:00"));
    // Read again, nothing new is asked of `date`.
    app.refresh_watch(AT + 10_000);
    assert_eq!(*asked.borrow(), asked_once);
}

#[test]
fn the_clock_setting_writes_the_times() {
    let dir = TempDir::new("app-watch-12h");
    let lines = line(AT - H, "finished", A);
    fs::write(dir.path().join("settings.json"), r#"{"clock":"12h"}"#).unwrap();
    let mut app = watching(&dir, &lines, Box::new(|_| None));
    app.open_watch(AT);
    let shown = screen(&mut app);
    assert!(shown.contains("finished 5:00 AM"), "{shown}");
}

#[test]
fn rows_are_named_as_the_usage_table_names_them() {
    let dir = TempDir::new("app-watch-names");
    let lines = [
        line(AT - H, "finished", A),
        line(AT - H, "failed", K),
        line(AT - H, "failed", "c"),
    ]
    .concat();
    let (send, feed) = Feed::from_sender();
    let mut app = watching(&dir, &lines, Box::new(|_| None)).with_tokens(feed);
    let mut history = History::default();
    for (id, name, folder, keeper) in [(A, "api-server", "web", false), (K, "", "", true)] {
        let label = Label {
            name: name.to_owned(),
            folder: folder.to_owned(),
            keeper,
        };
        let session = SessionHistory {
            label,
            ..SessionHistory::default()
        };
        history.sessions.insert(id.to_owned(), session);
    }
    send.send(Totals {
        history: Arc::new(history),
        progress: Progress::Ready,
        earliest_s: None,
    })
    .unwrap();
    app.poll_tokens(AT);
    app.open_watch(AT);
    let shown = screen(&mut app);
    for want in ["api-server · web", "  keeper", "  c "] {
        assert!(shown.contains(want), "{want:?} in {shown}");
    }
    // The fleet's "c" is live, so it has its own name and its state.
    let row = shown.lines().find(|l| l.contains(" c ")).unwrap();
    assert!(row.contains("permission"), "{row}");
}

#[test]
fn the_file_is_read_again_after_ten_seconds_either_way_and_a_new_span_at_once() {
    let dir = TempDir::new("app-watch-reread");
    let mut app = watching(&dir, &line(AT - 3 * H, "failed", A), Box::new(|_| None));
    let more = |app: &mut App| {
        let path = dir.path().join("state/logbook.jsonl");
        let mut file = OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(line(AT - 1, "finished", K).as_bytes())
            .unwrap();
        screen(app).contains("1 finished")
    };
    app.open_watch(AT);
    assert!(!more(&mut app));
    app.refresh_watch(AT + 9_999);
    assert!(!screen(&mut app).contains("1 finished"));
    app.refresh_watch(AT + 10_000);
    assert!(screen(&mut app).contains("1 finished"));
    // A clock stepped back does not put the next reading off.
    app.refresh_watch(AT - 1);
    assert!(!screen(&mut app).contains("watch · last 1 hour"));
    let mut term = term();
    app.handle_watch(Key::Char('['), &mut term, AT);
    app.handle_watch(Key::Char('['), &mut term, AT);
    let shown = screen(&mut app);
    assert!(shown.contains("watch · last 1 hour"), "{shown}");
    assert!(!shown.contains("1 failed"), "{shown}");
    app.handle_watch(Key::Char('q'), &mut term, AT);
    assert!(!app.watch_open());
    app.refresh_watch(AT + H);
    assert!(!app.watch_open());
}

#[test]
fn a_logbook_that_cannot_be_read_is_said() {
    let dir = TempDir::new("app-watch-unreadable");
    let mut app = watching(&dir, "", Box::new(|_| None));
    let path = dir.path().join("state/logbook.jsonl");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    app.open_watch(AT);
    assert!(screen(&mut app).contains("no logbook yet"));
    app.logbook = None;
    app.open_watch(AT);
    assert!(screen(&mut app).contains("no logbook yet"));
}
