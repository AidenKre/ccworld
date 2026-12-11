//! Tests for a selected ship that has no berth: the panel names it, no marker is drawn,
//! and the walk keys start from the last berth of its zone.

use super::*;

/// Fourteen blocked ships: four at the wooden docks, nine waiting in the anchorage, and `s0`,
/// the last to come, with no place at all.
fn full_pier() -> (Composer, FleetView) {
    let mut ships: Vec<Session> = (1..=13)
        .map(|i| session(&format!("s{i}"), &format!("n{i}"), blocked(10 + i)))
        .collect();
    let mut c = warmed(&view(ships.clone()));
    ships.insert(0, session("s0", "n0", blocked(99)));
    let v = view(ships);
    c.compose(&input(&v, None), 136, 40);
    (c, v)
}

#[test]
fn a_selected_ship_with_no_berth_is_named_and_no_other_ship_is_marked() {
    let (mut c, v) = full_pier();
    let f = c.compose(&input(&v, Some("s0")), 136, 40);
    assert!(text(&f, 37).contains("n0"), "{}", text(&f, 37));
    assert_eq!(c.marker(), None);
    let g = c.compose(&input(&v, Some("s3")), 136, 40);
    assert!(text(&g, 37).contains("n3"), "{}", text(&g, 37));
    assert!(c.marker().is_some());
}

#[test]
fn a_ship_with_no_berth_stands_at_the_last_berth_of_its_zone() {
    let (mut c, v) = full_pier();
    assert_eq!(c.unberthed(), None);
    c.compose(&input(&v, Some("s0")), 136, 40);
    let (id, x, y) = c.unberthed().cloned().unwrap_or_default();
    assert_eq!(id, "s0");
    let last = crate::world::layout::PIER[3];
    let scene = Scene::new(1);
    let view = scene.view();
    let (sx, sy) = view.to_screen(last.x, last.y);
    assert_eq!((x, y), (sx, sy));
    c.compose(&input(&v, Some("s3")), 136, 40);
    assert_eq!(c.unberthed(), None);
}
