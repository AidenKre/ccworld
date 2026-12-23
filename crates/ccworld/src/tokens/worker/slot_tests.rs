//! A test that only the newest snapshot is held for the drawing thread.

use std::sync::Arc;

use super::*;

#[test]
fn a_snapshot_nobody_took_is_let_go_when_a_newer_one_arrives() {
    let (send, feed) = Feed::from_sender();
    let histories: [Arc<History>; 3] = Default::default();
    for history in &histories {
        send.send(Snapshot {
            history: Arc::clone(history),
            progress: Progress::Ready,
            earliest_s: None,
        })
        .unwrap();
    }
    assert_eq!(histories.each_ref().map(Arc::strong_count), [1, 1, 2]);
    let held = feed.latest().map(|s| s.history);
    assert!(held.is_some_and(|h| Arc::ptr_eq(&h, &histories[2])));
    assert!(feed.latest().is_none());
}
