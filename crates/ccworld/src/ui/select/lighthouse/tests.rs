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
fn a_walk_between_ships_never_ends_on_the_lighthouse() {
    // Straight past the lamp, and from the one ship there is.
    let mut s = on("west");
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
