//! Tests for the words a panel says of a shared file, through [`detail_lines`].

use std::collections::BTreeMap;

use crate::model::types::{Activity, BlockReason, Clash, FleetView, Session};
use crate::ui::text::tests::{NOW_MS, session, view};
use crate::ui::text::{LocalTime, Tone, detail_lines};

/// A session and another called `name` that edited `file` three minutes ago.
fn shared(name: &str, file: &str, weak: bool) -> (Session, FleetView) {
    let mine = session(Activity::Working);
    let other = Session {
        id: "other".to_owned(),
        name: name.to_owned(),
        ..session(Activity::Working)
    };
    let clash = Clash {
        other: other.id.clone(),
        file: file.to_owned(),
        at_ms: NOW_MS - 180_000,
        until_ms: NOW_MS + 1,
        weak,
    };
    let view = FleetView {
        ships: vec![mine.clone(), other],
        clashes: BTreeMap::from([(mine.id.clone(), clash)]),
        ..view()
    };
    (mine, view)
}

fn one(s: &Session, view: &FleetView) -> String {
    let (one, _) = detail_lines(s, view, NOW_MS, LocalTime::utc());
    one.iter().map(|(text, _)| text.as_str()).collect()
}

#[test]
fn a_shared_file_is_named_after_what_the_session_does() {
    let (s, v) = shared("api", "routes.rs", false);
    assert_eq!(
        one(&s, &v),
        "working · also edited by api: routes.rs, 3m ago"
    );
    let (line, _) = detail_lines(&s, &v, NOW_MS, LocalTime::utc());
    assert_eq!(line.last().map(|seg| seg.1), Some(Tone::Alert));
}

#[test]
fn a_file_shared_with_another_worktree_says_so() {
    let (s, v) = shared("api", "routes.rs", true);
    assert_eq!(
        one(&s, &v),
        "working · also edited by api in another worktree: routes.rs, 3m ago"
    );
}

#[test]
fn long_names_are_cut_as_elsewhere_in_the_panel() {
    let (s, v) = shared(&"n".repeat(300), "routes.rs", false);
    assert_eq!(
        one(&s, &v),
        format!(
            "working · also edited by {}…: routes.rs, 3m ago",
            "n".repeat(119)
        )
    );
}

#[test]
fn a_blocked_session_keeps_all_its_words_ahead_of_the_clash() {
    let (mut s, mut v) = shared("api", "routes.rs", false);
    let blocked = Activity::Blocked {
        reason: BlockReason::Permission {
            tool: "Bash".to_owned(),
        },
        since_ms: NOW_MS,
    };
    s.activity = blocked;
    s.doing = Some("Bash: make all".to_owned());
    v.ships[0] = s.clone();
    let with = one(&s, &v);
    v.clashes.clear();
    let without = one(&s, &v);
    assert_eq!(
        with,
        format!("{without} · also edited by api: routes.rs, 3m ago")
    );
    assert_eq!(without, "wants Bash: make all");
}

#[test]
fn a_clash_with_a_session_not_in_the_view_says_nothing() {
    let (s, mut v) = shared("api", "routes.rs", false);
    v.ships.truncate(1);
    assert_eq!(one(&s, &v), "working");
}
