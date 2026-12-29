//! Tests for the size of a finished turn in the panel.

use super::tests::{NOW_MS, first_line, session, view};
use super::*;
use crate::model::types::TurnSize;

#[test]
fn a_finished_session_says_the_size_of_its_turn_as_far_as_it_is_known() {
    let s = session(Activity::Done {
        since_ms: NOW_MS - 240_000,
    });
    let said = |size: Option<TurnSize>| {
        let mut v = view();
        v.turns.extend(size.map(|size| (s.id.clone(), size)));
        first_line(&s, &v)
    };
    let size = |files, more| TurnSize {
        took_ms: 38 * 60_000,
        files,
        more,
    };
    assert_eq!(said(None), "finished 4m ago");
    assert_eq!(said(Some(size(0, false))), "finished 4m ago · took 38m");
    assert_eq!(
        said(Some(size(14, false))),
        "finished 4m ago · took 38m · 14 files edited"
    );
    assert_eq!(
        said(Some(size(1, false))),
        "finished 4m ago · took 38m · 1 file edited"
    );
    assert_eq!(
        said(Some(size(64, true))),
        "finished 4m ago · took 38m · 64+ files edited"
    );
}
