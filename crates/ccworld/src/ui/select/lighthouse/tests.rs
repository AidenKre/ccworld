//! Picking the lighthouse and leaving it, over hand-placed ships round a lamp at (100, 100).

use super::*;
use crate::model::types::{Activity, FleetView, Session};

const LAMP: (i32, i32) = (100, 100);
const DIRS: [Dir; 4] = [Dir::Left, Dir::Down, Dir::Up, Dir::Right];

fn ships(at: &[(&str, i32, i32)]) -> Vec<(String, i32, i32)> {
    at.iter().map(|s| (s.0.to_string(), s.1, s.2)).collect()
}

fn on(id: &str) -> Selection {
    let mut s = Selection::default();
    s.pick(id);
    s
}

fn round() -> Vec<(String, i32, i32)> {
    ships(&[
        ("west", 40, 100),
        ("south", 100, 160),
        ("north", 100, 40),
        ("east", 160, 100),
    ])
}

#[test]
fn toggling_selects_the_lighthouse_and_then_the_ship_that_was() {
    let mut s = on("west");
    assert!(!s.on_lighthouse());
    s.toggle_lighthouse();
    assert!(s.on_lighthouse());
    assert_eq!(s.get(), None);
    s.toggle_lighthouse();
    assert!(!s.on_lighthouse());
    assert_eq!(s.get(), Some("west"));
}

#[test]
fn from_the_lighthouse_each_key_goes_to_the_ship_that_way() {
    for (dir, want) in [
        (Dir::Left, "west"),
        (Dir::Down, "south"),
        (Dir::Up, "north"),
        (Dir::Right, "east"),
    ] {
        let mut s = Selection::default();
        s.toggle_lighthouse();
        s.walk(dir, &round(), None, LAMP);
        assert!(!s.on_lighthouse());
        assert_eq!(s.get(), Some(want), "{dir:?}");
    }
}

#[test]
fn a_walk_crosses_the_lighthouse_only_with_two_ships_or_more() {
    let mut s = on("west");
    s.walk(Dir::Right, &round(), None, LAMP);
    assert!(s.on_lighthouse(), "the lamp is the next cell of the row");
    s.walk(Dir::Right, &round(), None, LAMP);
    assert_eq!(s.get(), Some("east"));
    for dir in DIRS {
        let mut s = on("west");
        s.walk(dir, &ships(&[("west", 40, 100)]), None, LAMP);
        assert_eq!(s.get(), Some("west"), "{dir:?}");
        let mut s = Selection::default();
        s.walk(dir, &[], None, LAMP);
        assert!(!s.on_lighthouse(), "{dir:?}");
    }
}

#[test]
fn with_no_ship_in_the_picture_the_lighthouse_stays_selected() {
    for dir in DIRS {
        let mut s = Selection::default();
        s.toggle_lighthouse();
        s.walk(dir, &[], None, LAMP);
        assert!(s.on_lighthouse(), "{dir:?}");
    }
}

fn view(ids: &[(&str, Activity)]) -> FleetView {
    let ships = ids
        .iter()
        .map(|(id, activity)| Session {
            id: (*id).to_string(),
            pid: 1,
            cwd: "/w".into(),
            name: (*id).to_string(),
            activity: activity.clone(),
            model: None,
            branch: None,
            context: None,
            tokens_per_sec: 0,
            subagents: 0,
            turn_started_ms: None,
            doing: None,
            usage_share_pct: None,
            hooks_seen: true,
            compaction: None,
            cache: None,
        })
        .collect();
    FleetView {
        ships,
        ..FleetView::default()
    }
}

#[test]
fn the_lighthouse_stays_selected_while_its_ship_restarts_and_ends() {
    let mut s = on("a");
    s.toggle_lighthouse();
    s.follow("a", "b");
    s.ensure(&view(&[("c", Activity::Working)]));
    assert!(s.on_lighthouse());
    assert_eq!(s.get(), None);
    s.toggle_lighthouse();
    assert_eq!(s.get(), Some("b"), "the restarted ship was followed");
    s.ensure(&view(&[("c", Activity::Working)]));
    assert_eq!(s.get(), Some("c"));
}

#[test]
fn tab_leaves_the_lighthouse_for_the_queue_and_keeps_it_when_the_queue_is_empty() {
    let mut s = Selection::default();
    s.toggle_lighthouse();
    s.step_queue(true, &view(&[("w", Activity::Working)]));
    assert!(s.on_lighthouse());
    s.step_queue(true, &view(&[("d", Activity::Done { since_ms: 1 })]));
    assert!(!s.on_lighthouse());
    assert_eq!(s.get(), Some("d"));
}

#[test]
fn tab_stops_at_the_lighthouse_while_the_keeper_needs_attention_in_its_turn() {
    let blocked = |since_ms| Activity::Blocked {
        reason: crate::model::types::BlockReason::Question,
        since_ms,
    };
    let mut v = view(&[("old", blocked(10)), ("new", blocked(30))]);
    let mut keeper = v.ships[0].clone();
    keeper.id = "keeper".to_string();
    keeper.activity = blocked(20);
    v.keeper = Some(keeper.clone());
    let mut s = Selection::default();
    let mut seen = Vec::new();
    for _ in 0..4 {
        s.step_queue(true, &v);
        let at = if s.on_lighthouse() {
            "lamp"
        } else {
            s.get().unwrap()
        };
        seen.push(at.to_string());
    }
    assert_eq!(seen, ["old", "lamp", "new", "old"]);
    s.step_queue(false, &v);
    assert!(
        !s.on_lighthouse() && s.get() == Some("new"),
        "back from the head"
    );
    s.step_queue(false, &v);
    assert!(s.on_lighthouse(), "back onto the lighthouse");
    keeper.activity = Activity::Working;
    v.keeper = Some(keeper);
    s.step_queue(true, &v);
    assert_eq!(s.get(), Some("old"), "a working keeper is no stop");
    assert_eq!(super::super::attention_queue(&v), [0, 1], "ships only");
}

/// Two rows with a lighthouse far east in the second: `b` at x = 100 is nearest `d` below it.
const LAMP2: (i32, i32) = (500, 10);

fn two_rows() -> Vec<(String, i32, i32)> {
    ships(&[("a", 0, 0), ("b", 100, 0), ("c", 0, 10), ("d", 30, 10)])
}

/// `b` pressed `k` once: on `d`, aiming for the column of `b`.
fn aimed() -> Selection {
    let mut s = on("b");
    s.walk(Dir::Up, &two_rows(), None, LAMP2);
    assert_eq!((s.get(), s.goal), (Some("d"), Some(100)));
    s
}

#[test]
fn a_run_of_j_and_k_aims_for_the_column_it_began_in() {
    let mut s = aimed();
    s.walk(Dir::Down, &two_rows(), None, LAMP2);
    assert_eq!(
        s.get(),
        Some("b"),
        "j goes back to the column of b, not to a"
    );
    assert_eq!(s.goal, Some(100));
}

#[test]
fn a_key_that_is_not_j_or_k_forgets_the_column() {
    let mut s = aimed();
    s.walk(Dir::Right, &two_rows(), None, LAMP2);
    assert_eq!(
        (s.on_lighthouse(), s.goal),
        (true, None),
        "east of d is the lamp"
    );
    let mut s = aimed();
    s.forget_column();
    s.walk(Dir::Down, &two_rows(), None, LAMP2);
    assert_eq!(s.get(), Some("a"), "from d itself, a is the nearer column");
}

#[test]
fn picking_another_cell_or_the_lighthouse_forgets_the_column() {
    let mut s = aimed();
    s.pick("d");
    assert_eq!(s.goal, None);
    let mut s = aimed();
    s.toggle_lighthouse();
    assert_eq!(s.goal, None);
    s.toggle_lighthouse();
    s.walk(Dir::Down, &two_rows(), None, LAMP2);
    assert_eq!(s.get(), Some("a"));
}

#[test]
fn the_list_changing_under_the_selection_forgets_the_column() {
    let mut s = aimed();
    s.ensure(&view(&[("d", Activity::Working)]));
    assert_eq!(s.goal, Some(100), "d is still there: nothing changed");
    s.ensure(&view(&[("z", Activity::Working)]));
    assert_eq!((s.get(), s.goal), (Some("z"), None));
    let mut s = aimed();
    s.follow("x", "y");
    assert_eq!(s.goal, Some(100), "another ship's new id is not ours");
    s.follow("d", "e");
    assert_eq!((s.get(), s.goal), (Some("e"), None));
}

#[test]
fn a_walk_onto_the_lighthouse_keeps_the_column_and_tab_forgets_it() {
    let mut s = on("a");
    s.walk(Dir::Up, &two_rows(), None, (0, 10));
    s.walk(Dir::Up, &two_rows(), None, (0, 10));
    assert_eq!(
        s.goal,
        Some(0),
        "a run through the second row keeps its column"
    );
    let mut keeper = view(&[("a", Activity::Working)]).ships[0].clone();
    keeper.activity = Activity::Done { since_ms: 1 };
    let mut v = view(&[("a", Activity::Working)]);
    v.keeper = Some(keeper);
    let mut s = aimed();
    s.step_queue(true, &v);
    assert_eq!((s.on_lighthouse(), s.goal), (true, None));
}
