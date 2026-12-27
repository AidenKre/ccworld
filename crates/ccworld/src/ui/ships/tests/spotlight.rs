//! Tests for which blocked ship the lighthouse's beam finds.

use super::*;

fn spot(ships: Vec<Session>, selected: Option<&str>) -> Option<usize> {
    spotlight_target(&view(ships), selected, |_| true)
}

#[test]
fn the_spotlight_passes_over_a_blocked_ship_not_seen() {
    let v = view(vec![
        session("a", blocked(9)),
        session("w", Activity::Working),
        session("b", blocked(5)),
    ]);
    assert_eq!(spotlight_target(&v, Some("b"), |_| true), Some(2));
    assert_eq!(spotlight_target(&v, Some("b"), |i| i != 2), Some(0));
    assert_eq!(spotlight_target(&v, None, |i| i != 2), Some(0));
    assert_eq!(spotlight_target(&v, Some("a"), |i| i != 0), Some(2));
    assert_eq!(spotlight_target(&v, None, |i| i == 1), None);
}

#[test]
fn the_spotlight_prefers_the_selected_blocked_ship() {
    let ships = vec![session("a", blocked(5)), session("b", blocked(9))];
    assert_eq!(spot(ships, Some("b")), Some(1));
}

#[test]
fn the_spotlight_falls_to_the_longest_waiting() {
    let ships = vec![
        session("a", blocked(9)),
        session("w", Activity::Working),
        session("b", blocked(5)),
    ];
    assert_eq!(spot(ships.clone(), Some("w")), Some(2));
    assert_eq!(spot(ships.clone(), Some("zzz")), Some(2));
    assert_eq!(spot(ships, None), Some(2));
}

#[test]
fn the_spotlight_is_dark_without_a_blocked_ship() {
    let limited = Activity::Limited {
        resets_at_s: 1,
        since_ms: 0,
    };
    let ships = vec![
        session("a", limited),
        session("b", Activity::Done { since_ms: 1 }),
    ];
    assert_eq!(spot(ships, Some("a")), None);
}
