//! Picking the lighthouse and leaving it, over hand-placed ships round a lamp at (100, 100).

use super::*;
use crate::model::types::{Activity, FleetView, Session};

const DIRS: [Dir; 4] = [Dir::Left, Dir::Down, Dir::Up, Dir::Right];

/// Where the lamp stands.
const LAMP: Option<(i32, i32)> = Some((100, 100));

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

/// The selection after `L` on `id` and then `dir`, with the lamp in the middle of [`round`].
fn off_the_lamp(id: &str, dir: Dir) -> Selection {
    let mut s = on(id);
    s.toggle_lighthouse();
    s.step_dir(dir, &round(), None, LAMP);
    s
}

#[test]
fn from_the_lighthouse_a_key_goes_to_the_ship_that_way_from_the_lamp() {
    let want = ["west", "south", "north", "east"];
    for start in round() {
        for (dir, to) in DIRS.into_iter().zip(want) {
            let s = off_the_lamp(&start.0, dir);
            assert!(!s.on_lighthouse(), "{} {dir:?}", start.0);
            assert_eq!(s, on(to), "{} {dir:?}", start.0);
        }
    }
}

#[test]
fn l_again_goes_back_to_the_ship_that_was_selected() {
    for start in round() {
        let mut s = on(&start.0);
        s.toggle_lighthouse();
        assert_eq!(s.get(), None, "no ship while on the lighthouse");
        s.toggle_lighthouse();
        assert_eq!(s, on(&start.0));
    }
}

#[test]
fn the_next_walk_key_moves_from_the_ship_the_lamp_gave() {
    let mut s = off_the_lamp("north", Dir::Left);
    s.step_dir(Dir::Right, &round(), None, LAMP);
    assert_eq!(s, on("east"), "east is level with west, the way it points");
    s.toggle_lighthouse();
    s.toggle_lighthouse();
    assert_eq!(s, on("east"), "L and L keep the ship last walked to");
}

#[test]
fn from_the_lamp_a_key_with_nothing_that_way_comes_round_from_the_far_edge() {
    let above = ships(&[("far", 90, 10), ("near", 110, 80)]);
    let mut s = Selection::default();
    s.toggle_lighthouse();
    s.step_dir(Dir::Down, &above, None, LAMP);
    assert_eq!(
        s,
        on("far"),
        "nothing south of the lamp: round from the top"
    );
}

#[test]
fn from_the_lighthouse_the_ship_that_was_does_not_matter() {
    let mut s = Selection::default();
    s.toggle_lighthouse();
    s.step_dir(Dir::Down, &round(), None, LAMP);
    assert_eq!(s.get(), Some("south"));
    let ghost = ("gone".to_string(), 100, 100);
    let mut s = on("gone");
    s.toggle_lighthouse();
    s.step_dir(Dir::Left, &round(), Some(&ghost), LAMP);
    assert_eq!(s.get(), Some("west"));
}

#[test]
fn with_no_lamp_in_the_picture_the_lighthouse_stays_selected() {
    for dir in DIRS {
        let mut s = on("west");
        s.toggle_lighthouse();
        s.step_dir(dir, &round(), None, None);
        assert!(s.on_lighthouse(), "{dir:?}");
    }
}

#[test]
fn a_walk_passes_the_lighthouse_and_comes_round_at_the_edge() {
    let mut s = on("west");
    s.step_dir(Dir::Right, &round(), None, LAMP);
    assert_eq!(s.get(), Some("east"), "the lamp is no stop of the walk");
    s.step_dir(Dir::Right, &round(), None, LAMP);
    assert_eq!(s.get(), Some("west"), "east of east comes round to west");
    for dir in DIRS {
        let mut s = on("west");
        s.step_dir(dir, &ships(&[("west", 40, 100)]), None, LAMP);
        assert_eq!(s.get(), Some("west"), "{dir:?}");
        let mut s = Selection::default();
        s.step_dir(dir, &[], None, LAMP);
        assert!(!s.on_lighthouse(), "{dir:?}");
    }
}

#[test]
fn with_no_ship_in_the_picture_the_lighthouse_stays_selected() {
    for dir in DIRS {
        let mut s = Selection::default();
        s.toggle_lighthouse();
        s.step_dir(dir, &[], None, LAMP);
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
            tokens_per_min: 0,
            subagents: 0,
            turn_started_ms: None,
            doing: None,
            usage_share_pct: None,
            hooks_seen: true,
            compaction: None,
            cache: None,
            sign_ms: None,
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

/// `b` pressed `k` once: on `d`.
fn climbed() -> Selection {
    let mut s = on("b");
    s.step_dir(Dir::Up, &staggered(), None, LAMP);
    assert_eq!(s.get(), Some("d"));
    s
}

#[test]
fn the_opposite_key_goes_to_the_nearest_ship_that_way_not_back() {
    let mut s = climbed();
    s.step_dir(Dir::Down, &staggered(), None, LAMP);
    assert_eq!(s.get(), Some("a"), "a is nearer below d than b is");
    assert_eq!(s, on("a"), "nothing of the way there is kept");
}

#[test]
fn a_run_of_keys_leaves_nothing_behind_to_retrace() {
    let mut s = climbed();
    s.step_dir(Dir::Left, &staggered(), None, LAMP);
    assert_eq!(s, on("a"), "left of d");
    s.step_dir(Dir::Right, &staggered(), None, LAMP);
    assert_eq!(s, on("b"), "right of a: b lies level, d further up");
    s.step_dir(Dir::Down, &staggered(), None, LAMP);
    assert_eq!(s, on("d"), "nothing below b, so round to d");
}

#[test]
fn after_the_lighthouse_and_back_a_key_moves_as_it_would_have() {
    let mut s = climbed();
    s.toggle_lighthouse();
    s.toggle_lighthouse();
    assert_eq!(s, on("d"));
    s.step_dir(Dir::Down, &staggered(), None, LAMP);
    assert_eq!(s.get(), Some("a"));
}

#[test]
fn after_the_list_changes_a_key_moves_from_the_ship_then_selected() {
    let mut s = climbed();
    s.ensure(&view(&[("d", Activity::Working)]));
    assert_eq!(s, on("d"), "d is still there: nothing changed");
    s.ensure(&view(&[("b", Activity::Working)]));
    s.step_dir(Dir::Up, &staggered(), None, LAMP);
    assert_eq!(s.get(), Some("d"), "from b, which took d's place");
    s.follow("x", "y");
    assert_eq!(s.get(), Some("d"), "another ship's new id is not ours");
    s.follow("d", "e");
    assert_eq!(s, on("e"));
}

#[test]
fn a_ship_that_has_gone_is_not_walked_to_and_tab_goes_to_the_keeper() {
    let mut s = climbed();
    let without_b = ships(&[("a", 0, 100), ("d", 40, 40)]);
    s.step_dir(Dir::Down, &without_b, None, LAMP);
    assert_eq!(s.get(), Some("a"));
    s.step_dir(Dir::Right, &without_b, None, LAMP);
    assert_eq!(s.get(), Some("d"), "with b gone, d is the one to the right");
    let mut keeper = view(&[("a", Activity::Working)]).ships[0].clone();
    keeper.activity = Activity::Done { since_ms: 1 };
    let mut v = view(&[("a", Activity::Working)]);
    v.keeper = Some(keeper);
    let mut s = climbed();
    s.step_queue(true, &v);
    assert!(s.on_lighthouse());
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
                    s.step_dir(*key, &all, None, LAMP);
                    assert!(!s.on_lighthouse(), "{n} ships, {} step {i}", start.0);
                    assert!(s.get().is_some(), "{n} ships, {} step {i}", start.0);
                    walked += 1;
                }
            }
        }
    }
    assert!(walked > 5_000, "{walked}");
}
