//! Tests for a selected ship that has no berth: the panel names it, no marker is drawn,
//! and the walk keys start from the last slot of the area it lies in.

use super::*;

/// Thirteen working ships on twelve fishing slots: `s0` is the one with no slot. Blocked ships
/// would not do: those that do not fit the urgent dock wait in the anchorage.
fn full_pier() -> (Composer, FleetView) {
    let mut ships: Vec<Session> = (1..=12)
        .map(|i| session(&format!("s{i}"), &format!("n{i}"), Activity::Working))
        .collect();
    let mut c = warmed(&view(ships.clone()));
    ships.insert(0, session("s0", "n0", Activity::Working));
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
fn a_ship_with_no_berth_stands_at_the_last_slot_of_its_area() {
    let (mut c, v) = full_pier();
    assert_eq!(c.unberthed(), None);
    c.compose(&input(&v, Some("s0")), 136, 40);
    let (id, x, y) = c.unberthed().cloned().unwrap_or_default();
    assert_eq!(id, "s0");
    let last = crate::world::layout::FISHING[11];
    let scene = Scene::new(1);
    let view = scene.view();
    let (sx, sy) = view.to_screen(last.x, last.y);
    assert_eq!((x, y), (sx, sy));
    c.compose(&input(&v, Some("s3")), 136, 40);
    assert_eq!(c.unberthed(), None);
}
