//! Picking the lighthouse and leaving it, over hand-placed ships round a lamp at (100, 100).

use super::*;
use crate::model::types::{Activity, FleetView, Session};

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
fn from_the_lighthouse_a_key_only_goes_back_to_the_ship_that_was_selected() {
    for start in round() {
        for dir in DIRS {
            let mut s = on(&start.0);
            s.toggle_lighthouse();
            s.step_dir(dir, &round(), None);
            assert!(!s.on_lighthouse(), "{} {dir:?}", start.0);
            assert_eq!(s, on(&start.0), "{} {dir:?}", start.0);
            assert_eq!(s.get(), Some(start.0.as_str()), "{} {dir:?}", start.0);
        }
    }
    let ghost = ("gone".to_string(), 100, 100);
    let mut s = on("gone");
    s.toggle_lighthouse();
    s.step_dir(Dir::Right, &round(), Some(&ghost));
    assert_eq!(s.get(), Some("gone"), "an unberthed ship is still there");
}

#[test]
fn the_next_walk_key_after_going_back_moves_from_that_ship() {
    for start in round() {
        for (back, dir) in DIRS.iter().zip(DIRS.iter().rev()) {
            let mut by_lamp = on(&start.0);
            by_lamp.toggle_lighthouse();
            by_lamp.step_dir(*back, &round(), None);
            by_lamp.step_dir(*dir, &round(), None);
            let mut direct = on(&start.0);
            direct.step_dir(*dir, &round(), None);
            assert_eq!(by_lamp, direct, "{} {back:?} {dir:?}", start.0);
        }
    }
    let mut s = on("west");
    s.toggle_lighthouse();
    s.step_dir(Dir::Right, &round(), None);
    assert_eq!(s.get(), Some("west"));
    s.step_dir(Dir::Right, &round(), None);
    assert_eq!(s.get(), Some("east"));
}

#[test]
fn j_then_k_from_the_lighthouse_goes_back_and_then_up_from_that_ship() {
    let mut s = on("b");
    s.toggle_lighthouse();
    s.step_dir(Dir::Down, &staggered(), None);
    assert_eq!(
        (s.get(), s.trail.len()),
        (Some("b"), 0),
        "j only goes back to b"
    );
    s.step_dir(Dir::Up, &staggered(), None);
    assert_eq!(
        (s.get(), s.trail.clone()),
        (Some("d"), vec![("b".to_string(), Dir::Up, false)]),
        "k moves up from b"
    );
}

#[test]
fn from_the_lighthouse_with_no_ship_to_go_back_to_a_key_picks_the_first_ship() {
    let mut s = Selection::default();
    s.toggle_lighthouse();
    s.step_dir(Dir::Down, &round(), None);
    assert_eq!(s.get(), Some("west"));
    let mut s = on("gone");
    s.toggle_lighthouse();
    s.step_dir(Dir::Left, &round(), None);
    assert_eq!(s.get(), Some("west"));
}

#[test]
fn a_walk_passes_the_lighthouse_and_comes_round_at_the_edge() {
    let mut s = on("west");
    s.step_dir(Dir::Right, &round(), None);
    assert_eq!(s.get(), Some("east"), "the lamp is no stop of the walk");
    s.forget_run();
    s.step_dir(Dir::Right, &round(), None);
    assert_eq!(s.get(), Some("west"), "east of east comes round to west");
    for dir in DIRS {
        let mut s = on("west");
        s.step_dir(dir, &ships(&[("west", 40, 100)]), None);
        assert_eq!(s.get(), Some("west"), "{dir:?}");
        let mut s = Selection::default();
        s.step_dir(dir, &[], None);
        assert!(!s.on_lighthouse(), "{dir:?}");
    }
}

#[test]
fn with_no_ship_in_the_picture_the_lighthouse_stays_selected() {
    for dir in DIRS {
        let mut s = Selection::default();
        s.toggle_lighthouse();
        s.step_dir(dir, &[], None);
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

/// `d` lies up from `b`, and `a` is the nearer ship down from `d`.
fn staggered() -> Vec<(String, i32, i32)> {
    ships(&[("a", 0, 100), ("b", 100, 100), ("d", 40, 40)])
}

/// `b` pressed `k` once: on `d`, with `b` to go back to.
fn climbed() -> Selection {
    let mut s = on("b");
    s.step_dir(Dir::Up, &staggered(), None);
    assert_eq!(s.get(), Some("d"));
    assert_eq!(s.trail, [("b".to_string(), Dir::Up, false)]);
    s
}

#[test]
fn the_opposite_key_goes_back_to_the_ship_the_run_left() {
    let mut s = climbed();
    s.step_dir(Dir::Down, &staggered(), None);
    assert_eq!(s.get(), Some("b"), "j goes back to b, not to the nearer a");
    assert_eq!(s.trail, []);
    s.step_dir(Dir::Down, &staggered(), None);
    assert_eq!(
        s.get(),
        Some("d"),
        "then on: nothing below b, so round to d"
    );
}

#[test]
fn a_key_that_is_not_a_walk_key_ends_the_run() {
    let mut s = climbed();
    s.step_dir(Dir::Left, &staggered(), None);
    assert_eq!(s.get(), Some("a"), "left of d");
    assert_eq!(s.trail.len(), 2);
    s.step_dir(Dir::Right, &staggered(), None);
    s.step_dir(Dir::Down, &staggered(), None);
    assert_eq!(s.get(), Some("b"), "l and j retrace h and k");
    let mut s = climbed();
    s.forget_run();
    s.step_dir(Dir::Down, &staggered(), None);
    assert_eq!(s.get(), Some("a"), "from d itself, a is the nearer");
}

#[test]
fn picking_another_ship_or_the_lighthouse_ends_the_run() {
    let mut s = climbed();
    s.pick("d");
    assert_eq!(s.trail, []);
    let mut s = climbed();
    s.toggle_lighthouse();
    assert_eq!(s.trail, []);
    s.toggle_lighthouse();
    s.step_dir(Dir::Down, &staggered(), None);
    assert_eq!(s.get(), Some("a"));
}

#[test]
fn the_list_changing_under_the_selection_ends_the_run() {
    let mut s = climbed();
    s.ensure(&view(&[("d", Activity::Working)]));
    assert_eq!(s.trail.len(), 1, "d is still there: nothing changed");
    s.ensure(&view(&[("z", Activity::Working)]));
    assert_eq!((s.get(), s.trail.len()), (Some("z"), 0));
    let mut s = climbed();
    s.follow("x", "y");
    assert_eq!(s.trail.len(), 1, "another ship's new id is not ours");
    s.follow("d", "e");
    assert_eq!((s.get(), s.trail.len()), (Some("e"), 0));
}

#[test]
fn going_back_to_a_ship_that_has_gone_moves_on_instead_and_tab_ends_the_run() {
    let mut s = climbed();
    let without_b = ships(&[("a", 0, 100), ("d", 40, 40)]);
    s.step_dir(Dir::Down, &without_b, None);
    assert_eq!(s.get(), Some("a"), "b is gone: j moves on from d");
    assert_eq!(s.trail.len(), 1, "and a new run starts there");
    let mut keeper = view(&[("a", Activity::Working)]).ships[0].clone();
    keeper.activity = Activity::Done { since_ms: 1 };
    let mut v = view(&[("a", Activity::Working)]);
    v.keeper = Some(keeper);
    let mut s = climbed();
    s.step_queue(true, &v);
    assert_eq!((s.on_lighthouse(), s.trail.len()), (true, 0));
}

/// `n` ships spread over three rows and several columns, as a harbour of that many fills.
fn fleet(n: usize) -> Vec<(String, i32, i32)> {
    (0..n)
        .map(|i| {
            let i32_i = i32::try_from(i).unwrap_or(0);
            (
                format!("s{i}"),
                20 + 37 * (i32_i % 5),
                40 + 60 * (i32_i % 3),
            )
        })
        .collect()
}

#[test]
fn no_walk_key_ever_lands_on_the_lighthouse_over_fleets_of_one_to_twelve_ships() {
    let mut walked = 0;
    for n in 1..=12 {
        let all = fleet(n);
        for start in &all {
            for first in 0..4_usize {
                let mut s = on(&start.0);
                for (i, key) in DIRS.iter().cycle().skip(first).take(24).enumerate() {
                    s.step_dir(*key, &all, None);
                    assert!(!s.on_lighthouse(), "{n} ships, {} step {i}", start.0);
                    assert!(s.get().is_some(), "{n} ships, {} step {i}", start.0);
                    walked += 1;
                }
            }
        }
    }
    assert!(walked > 5_000, "{walked}");
}
