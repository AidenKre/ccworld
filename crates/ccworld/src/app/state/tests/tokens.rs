//! Tests for taking the token history from the worker: the newest snapshot wins, an app with
//! no worker has none, and stopping an app with no worker does nothing.

use std::sync::Arc;

use super::*;
use crate::tokens::History;
use crate::tokens::ingest::Progress;
use crate::tokens::worker::{Feed, Snapshot};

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
