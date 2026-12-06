//! Tests for a selected ship that has no berth: the panel names it, no brackets are drawn,
//! and the walk keys start from the last berth of its zone.

use super::*;
use crate::world::fixed::fx;

/// Nine blocked ships on a pier of eight: `s0` is the one with no berth.
fn full_pier() -> (Composer, FleetView) {
    let mut ships: Vec<Session> = (1..=8)
        .map(|i| session(&format!("s{i}"), &format!("n{i}"), blocked(10 + i)))
        .collect();
    let mut c = warmed(&view(ships.clone()));
    ships.insert(0, session("s0", "n0", blocked(99)));
    let v = view(ships);
    c.compose(&input(&v, None), 136, 40, NONE);
    (c, v)
}

fn corner_count(f: &Frame) -> usize {
    (0..40)
        .map(|r| text(f, r).chars().filter(|c| "┌┐└┘".contains(*c)).count())
        .sum()
}

#[test]
fn a_selected_ship_with_no_berth_is_named_and_no_other_ship_is_bracketed() {
    let (mut c, v) = full_pier();
    let f = c.compose(&input(&v, Some("s0")), 136, 40, NONE);
    assert!(text(&f, 37).contains("n0"), "{}", text(&f, 37));
    assert_eq!(corner_count(&f), 0);
    let g = c.compose(&input(&v, Some("s3")), 136, 40, NONE);
    assert!(text(&g, 37).contains("n3"), "{}", text(&g, 37));
    assert_eq!(corner_count(&g), 4);
}

#[test]
fn a_ship_with_no_berth_stands_at_the_last_berth_of_its_zone() {
    let (mut c, v) = full_pier();
    assert_eq!(c.unberthed(), None);
    c.compose(&input(&v, Some("s0")), 136, 40, NONE);
    let (id, x, y) = c.unberthed().cloned().unwrap_or_default();
    assert_eq!(id, "s0");
    let last = crate::world::layout::PIER[7];
    let scene = Scene::new(1);
    let view = scene.view();
    let (sx, sy) = view.to_screen(last.x, last.y);
    assert_eq!((x, y), (sx, sy - view.len(fx(5), 1)));
    c.compose(&input(&v, Some("s3")), 136, 40, NONE);
    assert_eq!(c.unberthed(), None);
}
