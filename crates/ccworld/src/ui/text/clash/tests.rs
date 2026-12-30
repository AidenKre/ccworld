//! Tests for the words a panel says of a shared file, through [`detail_lines`].

use std::collections::BTreeMap;

use crate::model::types::{Activity, BlockReason, Clash, FleetView, Session};
use crate::ui::hud::{Hud, draw_hud};
use crate::ui::labels::TextGrid;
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
        tangle: 0,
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
fn a_shared_file_is_named_before_what_the_session_does() {
    let (s, v) = shared("api", "routes.rs", false);
    assert_eq!(
        one(&s, &v),
        "also edited by api: routes.rs, 3m ago · working"
    );
    let (line, _) = detail_lines(&s, &v, NOW_MS, LocalTime::utc());
    let tones: Vec<Tone> = line.iter().map(|seg| seg.1).collect();
    assert_eq!(tones, [Tone::Alert, Tone::Dim, Tone::Text]);
}

#[test]
fn a_file_shared_with_another_worktree_says_so() {
    let (s, v) = shared("api", "routes.rs", true);
    assert_eq!(
        one(&s, &v),
        "api edited this in another worktree: routes.rs, 3m ago · working"
    );
}

#[test]
fn long_names_are_cut_as_elsewhere_in_the_panel() {
    let (s, v) = shared(&"n".repeat(300), "routes.rs", false);
    assert_eq!(
        one(&s, &v),
        format!(
            "also edited by {}…: routes.rs, 3m ago · working",
            "n".repeat(119)
        )
    );
}

/// `session` that has asked to run a command, with its view.
fn blocked() -> (Session, FleetView) {
    let (mut s, mut v) = shared("api", "routes.rs", false);
    s.activity = Activity::Blocked {
        reason: BlockReason::Permission {
            tool: "Bash".to_owned(),
        },
        since_ms: NOW_MS,
    };
    s.doing = Some("Bash: make all".to_owned());
    v.ships[0] = s.clone();
    (s, v)
}

#[test]
fn a_blocked_session_keeps_all_its_words_ahead_of_the_clash() {
    let (s, mut v) = blocked();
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
fn an_error_and_a_plan_limit_come_before_the_clash_too() {
    for (activity, start) in [
        (
            Activity::Error {
                message: "boom".to_owned(),
                since_ms: NOW_MS,
            },
            "error: boom · also edited by api: ",
        ),
        (
            Activity::Limited {
                resets_at_s: NOW_MS / 1000 + 60,
                since_ms: NOW_MS,
            },
            "limit · resets ",
        ),
    ] {
        let (mut s, mut v) = shared("api", "routes.rs", false);
        s.activity = activity;
        v.ships[0] = s.clone();
        let line = one(&s, &v);
        assert!(line.starts_with(start), "{line}");
        assert!(
            line.ends_with(" · also edited by api: routes.rs, 3m ago"),
            "{line}"
        );
    }
}

/// The panel's top row as an 80 column window draws it with `s` selected.
fn top_row(s: &Session, view: &FleetView) -> String {
    let mut grid = TextGrid::new(80, 6);
    let hud = Hud {
        view,
        selected: Some(s),
        rename: None,
        notices: &[],
        now_ms: NOW_MS,
        local: LocalTime::utc(),
    };
    draw_hud(&mut grid, &hud);
    let row = grid.cells().into_iter().filter(|&(_, row, ..)| row == 3);
    row.map(|(_, _, ch, _)| ch).collect()
}

#[test]
fn at_80_columns_a_long_command_leaves_the_clash_and_its_age_whole() {
    for (weak, words) in [
        (false, "also edited by api: routes.rs, 3m ago"),
        (
            true,
            "api edited this in another worktree: routes.rs, 3m ago",
        ),
    ] {
        let (mut s, mut v) = shared("api", "routes.rs", weak);
        s.name = "web".to_owned();
        s.doing = Some("cargo test --workspace --all-features -- --nocapture".to_owned());
        v.ships[0] = s.clone();
        let row = top_row(&s, &v);
        let start = format!("╭─ web ── {words} · working: ");
        assert!(row.starts_with(&start), "{row}");
    }
}

#[test]
fn a_clash_with_a_session_not_in_the_view_says_nothing() {
    let (s, mut v) = shared("api", "routes.rs", false);
    v.ships.truncate(1);
    assert_eq!(one(&s, &v), "working");
}
