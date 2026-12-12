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
    let (sx, sy) = view.to_screen(last.x, last.row);
    assert_eq!((x, y), (sx, sy));
    c.compose(&input(&v, Some("s3")), 136, 40);
    assert_eq!(c.unberthed(), None);
}

#[test]
fn a_ship_without_a_slot_does_not_shift_the_others() {
    let mut ships: Vec<Session> = (1..=13)
        .map(|i| session(&format!("s{i}"), &format!("n{i}"), blocked(10 + i)))
        .collect();
    let mut c = warmed(&view(ships.clone()));
    let mut harbour = Harbour::default();
    let settled = view(ships.clone());
    for t in WARM_UP {
        ship_draws(&settled, &mut harbour, t);
    }
    // Thirteen ships take two calls more than `warmed` makes to all set off (three a call).
    for t_ms in [T0 - 3_600, T0 - 3_400] {
        let more = ComposeInput {
            t_ms,
            ..input(&settled, None)
        };
        c.compose(&more, 136, 40);
        ship_draws(&settled, &mut harbour, t_ms);
    }
    // A second before `T0`, so the beam has finished swinging to the ship it ends on.
    let earlier = ComposeInput {
        t_ms: T0 - 1_000,
        ..input(&settled, Some("s8"))
    };
    c.compose(&earlier, 136, 40);
    reference(&mut harbour, &settled, 1);
    // The fourteenth blocked ship comes first in the list, but the wooden docks and the
    // anchorage are full.
    ships.insert(0, session("s0", "n0", blocked(99)));
    let v = view(ships);
    let f = c.compose(&input(&v, Some("s8")), 136, 40);
    let ids: Vec<&str> = c.positions().iter().map(|p| p.0.as_str()).collect();
    let want: Vec<String> = (1..=13).map(|i| format!("s{i}")).collect();
    assert_eq!(ids, want);
    let (placed, drawn) = reference(&mut harbour, &v, 1);
    assert_eq!(placed.iter().map(|p| p.ship_idx).min(), Some(1));
    for (i, p) in placed.iter().enumerate() {
        assert_eq!(c.positions()[i].1, drawn[i].spot.0);
        assert_eq!(c.positions()[i].2, drawn[i].spot.1);
        assert_eq!(c.positions()[i].0, v.ships[p.ship_idx].id);
    }
    let cells = label_cells(&v, &placed, &drawn, 1, Some(7));
    for (p, (col, row)) in placed.iter().zip(&cells) {
        let name = &v.ships[p.ship_idx].name;
        assert!(
            text(&f, *row).contains(name.as_str()),
            "{name} at {col},{row}: {}",
            text(&f, *row)
        );
    }
    let marker = c.marker().expect("a marker round s8");
    assert!(shows_marked(&f, &placed, Some(7), marker));
    assert!(!shows_marked(&f, &placed, Some(6), marker));
    assert!(!shows_picture(&f, &placed, Some(7)));
    assert_eq!(
        c.marker(),
        Some(Marker::round(drawn[7].body, 1, marker_rows(1)))
    );
}
