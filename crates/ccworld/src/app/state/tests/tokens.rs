//! Tests for taking the token history from the worker: the newest snapshot wins, an app with
//! no worker has none, stopping an app with no worker does nothing, and the live sessions'
//! labels go to the worker when they change.

use std::cell::Cell;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::rc::Rc;
use std::sync::Arc;

use ccworld_term::Key;

use super::*;
use crate::app::slow::Slow;
use crate::app::sources::{Probe, Sources};
use crate::claude::transcript::TranscriptFacts;
use crate::model::types::{Activity, FleetView, Session};
use crate::paths::Paths;
use crate::tokens::ingest::Progress;
use crate::tokens::range::Range;
use crate::tokens::worker::{Feed, Snapshot};
use crate::tokens::{Counts, History, Label, Labels, Tally};

fn snapshot(progress: Progress, earliest_s: u64) -> Snapshot {
    Snapshot {
        history: Arc::new(History::default()),
        progress,
        earliest_s: Some(earliest_s),
    }
}

#[test]
fn an_app_with_no_worker_has_no_totals_and_stops_cleanly() {
    let dir = TempDir::new("app-tokens-none");
    let mut app = app(&dir.path().join("names.json"));
    app.poll_tokens(0);
    app.finish_tokens();
    assert!(app.tokens().is_none());
}

#[test]
fn the_newest_snapshot_that_has_arrived_is_kept() {
    let dir = TempDir::new("app-tokens-newest");
    let (send, feed) = Feed::from_sender();
    let mut app = app(&dir.path().join("names.json")).with_tokens(feed);
    app.poll_tokens(0);
    assert!(app.tokens().is_none());
    send.send(snapshot(Progress::Reading { done: 1, found: 3 }, 10))
        .unwrap();
    send.send(snapshot(Progress::Ready, 20)).unwrap();
    app.poll_tokens(0);
    let held = app.tokens().unwrap();
    assert_eq!(
        (held.progress, held.earliest_s),
        (Progress::Ready, Some(20))
    );
    // Nothing new: what is held stays.
    app.poll_tokens(0);
    assert_eq!(app.tokens().unwrap().earliest_s, Some(20));
    app.finish_tokens();
}

fn ship(id: &str, name: &str) -> Session {
    Session {
        id: id.to_owned(),
        pid: 1,
        cwd: "/w".into(),
        name: name.to_owned(),
        activity: Activity::Working,
        model: None,
        branch: None,
        context: None,
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: false,
        compaction: None,
        cache: None,
        sign_ms: None,
    }
}

fn label(name: &str, keeper: bool) -> Label {
    Label {
        name: name.to_owned(),
        folder: String::new(),
        keeper,
    }
}

#[test]
fn the_live_names_and_the_keeper_go_to_the_worker_only_when_they_change() {
    let dir = TempDir::new("app-tokens-labels");
    let (_send, labelled, feed) = Feed::wired();
    let mut app = app(&dir.path().join("names.json")).with_tokens(feed);
    let mut view = FleetView {
        ships: vec![ship("a", "api"), ship("b", "docs")],
        keeper: Some(ship("k", "keeper")),
        ..FleetView::default()
    };
    app.send_token_labels(&view);
    let given = labelled.try_recv().unwrap();
    let want: Labels = [
        ("a".to_owned(), label("api", false)),
        ("b".to_owned(), label("docs", false)),
        ("k".to_owned(), label("", true)),
    ]
    .into();
    assert_eq!(given, want);
    for _ in 0..3 {
        app.send_token_labels(&view);
    }
    assert!(
        labelled.try_recv().is_err(),
        "nothing changed: nothing sent"
    );
    view.ships[0].name = "web".to_owned();
    view.ships.pop();
    app.send_token_labels(&view);
    let given = labelled.try_recv().unwrap();
    let want: Labels = [
        ("a".to_owned(), label("web", false)),
        ("k".to_owned(), label("", true)),
    ]
    .into();
    assert_eq!(given, want);
    assert!(labelled.try_recv().is_err());
}

/// The labels of `view` as the worker is given them, built the long way.
fn labels_of(view: &FleetView) -> Labels {
    let named = view
        .ships
        .iter()
        .map(|s| (s.id.clone(), label(&s.name, false)));
    let keeper = view.keeper.iter().map(|k| (k.id.clone(), label("", true)));
    named.chain(keeper).collect()
}

#[test]
fn the_check_for_current_labels_agrees_with_building_them() {
    let dir = TempDir::new("app-tokens-labels-current");
    let (_send, _labelled, feed) = Feed::wired();
    let mut app = app(&dir.path().join("names.json")).with_tokens(feed);
    let view = |ships: &[(&str, &str)], keeper: Option<&str>| FleetView {
        ships: ships.iter().map(|(id, n)| ship(id, n)).collect(),
        keeper: keeper.map(|k| ship(k, "keeper")),
        ..FleetView::default()
    };
    let first = view(&[("a", "api"), ("b", "docs")], Some("k"));
    app.send_token_labels(&first);
    assert!(app.labels_are_current(&first));
    let others = [
        view(&[("a", "api"), ("b", "docs")], Some("k")),
        view(&[("a", "web"), ("b", "docs")], Some("k")),
        view(&[("a", "api"), ("b", "docs")], None),
        view(&[("a", "api"), ("b", "docs")], Some("j")),
        view(&[("a", "api")], Some("k")),
        view(&[("a", "api"), ("b", "docs"), ("c", "x")], Some("k")),
        view(&[("a", "api"), ("c", "docs")], Some("k")),
        view(&[("a", "api"), ("b", "")], Some("k")),
        view(&[("a", "api"), ("b", "docs")], Some("a")),
        view(&[("a", "api"), ("a", "docs")], Some("k")),
        view(&[("a", "api"), ("b", "docs"), ("k", "")], None),
        view(&[], None),
    ];
    for (i, other) in others.iter().enumerate() {
        let same = labels_of(other) == app.token_labels;
        assert_eq!(app.labels_are_current(other), same, "view {i}");
    }
    assert!(!app.labels_are_current(&view(&[], None)));
}

#[test]
fn an_app_with_no_worker_keeps_no_labels() {
    let dir = TempDir::new("app-tokens-labels-none");
    let mut app = app(&dir.path().join("names.json"));
    let view = FleetView {
        ships: vec![ship("a", "api")],
        ..FleetView::default()
    };
    app.send_token_labels(&view);
    assert!(app.token_labels.is_empty());
}

/// A snapshot in which each `(session, UTC hour start, output, subagents' part)` was written;
/// `done` says every transcript has been read once.
fn written(done: bool, hours: &[(&str, u64, u64, u64)]) -> Snapshot {
    let mut history = History {
        backfill_done: done,
        ..History::default()
    };
    for &(id, hour, output, subagent_output) in hours {
        let tally = Tally {
            counts: Counts {
                output,
                ..Counts::default()
            },
            subagent_output,
            ..Tally::default()
        };
        let session = history.sessions.entry(id.to_owned()).or_default();
        session.hours.insert(hour, tally);
    }
    Snapshot {
        history: Arc::new(history),
        progress: Progress::Ready,
        earliest_s: None,
    }
}

#[test]
fn the_share_of_usage_counts_what_subagents_wrote() {
    let dir = TempDir::new("app-tokens-share");
    let (send, feed) = Feed::from_sender();
    let mut app = app(&dir.path().join("names.json")).with_tokens(feed);
    let files = [file("a", 11, 1), file("b", 12, 2), file("c", 13, 3)];
    let own = |tokens| TranscriptFacts {
        output: vec![(NOW, tokens)],
        ..TranscriptFacts::default()
    };
    app.fleet.update(&crate::model::types::Snapshot {
        now_ms: NOW,
        sessions: files.to_vec(),
        transcripts: [("a".to_owned(), own(100)), ("b".to_owned(), own(300))].into(),
        ..crate::model::types::Snapshot::default()
    });
    let shares = |app: &App| {
        let ships = app.fleet.view(NOW).ships;
        let of = |id| ships.iter().find(|s| s.id == id).unwrap().usage_share_pct;
        (of("a"), of("b"))
    };
    // `NOW` is in the hour from 97,200 s, and five hours before it in the one from 79,200 s.
    let hours = [
        ("a", 97_200, 700, 600),
        ("b", 97_200, 200, 0),
        ("b", 79_200, 100, 0),
        ("b", 75_600, 5_000, 0),
        ("ended", 97_200, 9_000, 0),
    ];
    // A history still being read for the first time says too little to go by.
    send.send(written(false, &hours)).unwrap();
    app.poll_tokens(0);
    assert_eq!(shares(&app), (Some(25), Some(75)));
    send.send(written(true, &hours)).unwrap();
    app.poll_tokens(0);
    assert_eq!(shares(&app), (Some(70), Some(30)));
}

#[test]
fn a_saved_history_gives_no_shares_until_this_run_has_caught_up() {
    let dir = TempDir::new("app-tokens-catch-up");
    let (send, feed) = Feed::from_sender();
    let mut app = app(&dir.path().join("names.json")).with_tokens(feed);
    let files = [file("a", 11, 1), file("b", 12, 2)];
    let own = |tokens| TranscriptFacts {
        output: vec![(NOW, tokens)],
        ..TranscriptFacts::default()
    };
    app.fleet.update(&crate::model::types::Snapshot {
        now_ms: NOW,
        sessions: files.to_vec(),
        transcripts: [("a".to_owned(), own(100)), ("b".to_owned(), own(300))].into(),
        ..crate::model::types::Snapshot::default()
    });
    let mut share_after = |progress, a, b| {
        let hours = [("a", 97_200, a, 0), ("b", 97_200, b, 0)];
        send.send(Snapshot {
            progress,
            ..written(true, &hours)
        })
        .unwrap();
        app.poll_tokens(0);
        app.fleet.view(NOW).ships[0].usage_share_pct
    };
    let reading = Progress::Reading { done: 1, found: 3 };
    assert_eq!(share_after(reading, 900, 100), Some(25));
    assert_eq!(share_after(Progress::Ready, 700, 300), Some(70));
    // A transcript that appears later is read without the shares going back.
    assert_eq!(share_after(reading, 600, 400), Some(60));
    assert_eq!(share_after(Progress::Ready, 200, 800), Some(20));
}

#[test]
fn the_live_sessions_and_their_transcripts_go_to_the_worker_only_when_they_change() {
    let dir = TempDir::new("app-tokens-watch");
    let paths = Paths {
        claude_dir: dir.path().join(".claude"),
        state_dir: dir.path().join("state"),
        config_dir: dir.path().join("config"),
        home: dir.path().to_path_buf(),
    };
    let session = |pid: u32, id: &str| {
        let text = format!(r#"{{"pid":{pid},"sessionId":"{id}","cwd":"/w","startedAt":1000}}"#);
        dir.write(&format!(".claude/sessions/{pid}.json"), &text);
    };
    let probe: Probe = Box::new(|pids, _| Some(pids.iter().map(|&pid| (pid, 1)).collect()));
    let uid = fs::metadata(dir.path()).unwrap().uid();
    let slow = Slow::new(paths.clone(), uid);
    let mut sources = Sources::new(paths.clone(), probe, false, slow);
    let (watched, feed) = Feed::watching();
    let mut app = app(&dir.path().join("names.json")).with_tokens(feed);
    sources.poll(2_000);
    app.send_token_watch(&sources);
    // No session is live, which the worker must hear too.
    assert!(watched.try_recv().unwrap().is_empty());
    app.send_token_watch(&sources);
    assert!(watched.try_recv().is_err(), "nothing changed: nothing sent");
    session(11, "s1");
    sources.poll(4_000);
    app.send_token_watch(&sources);
    let given = watched.try_recv().unwrap();
    assert_eq!(
        given.into_iter().collect::<Vec<_>>(),
        [("s1".to_owned(), None)]
    );
    app.send_token_watch(&sources);
    assert!(watched.try_recv().is_err());
    let main = paths.projects_dir().join("-w/s1.jsonl");
    fs::create_dir_all(main.parent().unwrap()).unwrap();
    fs::write(&main, "{}\n").unwrap();
    sources.poll(6_000);
    app.send_token_watch(&sources);
    assert_eq!(watched.try_recv().unwrap()["s1"], Some(main));
    session(11, "s2");
    sources.poll(8_000);
    app.send_token_watch(&sources);
    let ids: Vec<String> = watched.try_recv().unwrap().into_keys().collect();
    assert_eq!(ids, ["s2"]);
}

#[test]
fn a_refresh_of_a_long_range_does_not_ask_date_again() {
    let dir = TempDir::new("app-tokens-date");
    let (send, feed) = Feed::from_sender();
    let mut app = app(&dir.path().join("names.json")).with_tokens(feed);
    let calls = Rc::new(Cell::new(0));
    let counted = Rc::clone(&calls);
    app.date = Box::new(move |_| {
        counted.set(counted.get() + 1);
        Some("+0100".to_owned())
    });
    let mut term = term();
    app.open_usage(NOW);
    let mut range = Range::DEFAULT;
    while range.label() != "2w" {
        app.handle_usage(Key::Char(']'), &mut term, NOW);
        range = range.next();
    }
    let before = calls.get();
    send.send(snapshot(Progress::Ready, 20)).unwrap();
    app.poll_tokens(NOW + 2_000);
    app.refresh_usage(NOW + 2_000);
    assert_eq!(calls.get(), before);
}
