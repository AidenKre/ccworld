//! Tests for taking the token history from the worker: the newest snapshot wins, an app with
//! no worker has none, stopping an app with no worker does nothing, and the live sessions'
//! labels go to the worker when they change.

use std::sync::Arc;

use super::*;
use crate::model::types::{Activity, FleetView, Session};
use crate::tokens::ingest::Progress;
use crate::tokens::worker::{Feed, Snapshot};
use crate::tokens::{History, Label, Labels};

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
    app.poll_tokens();
    app.finish_tokens();
    assert!(app.tokens().is_none());
}

#[test]
fn the_newest_snapshot_that_has_arrived_is_kept() {
    let dir = TempDir::new("app-tokens-newest");
    let (send, feed) = Feed::from_sender();
    let mut app = app(&dir.path().join("names.json")).with_tokens(feed);
    app.poll_tokens();
    assert!(app.tokens().is_none());
    send.send(snapshot(Progress::Reading { done: 1, found: 3 }, 10))
        .unwrap();
    send.send(snapshot(Progress::Ready, 20)).unwrap();
    app.poll_tokens();
    let held = app.tokens().unwrap();
    assert_eq!(
        (held.progress, held.earliest_s),
        (Progress::Ready, Some(20))
    );
    // Nothing new: what is held stays.
    app.poll_tokens();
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
        tokens_per_sec: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: false,
        compaction: None,
        cache: None,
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
