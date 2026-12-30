//! Tests for slack sails on the whole screen: the ship and its label turn in the same frame,
//! and the next sign gives back the frame of a ship that was never quiet.

use super::*;
use crate::gallery::raster;
use crate::model::types::QUIET_AFTER_MS;

/// Two working sessions; `s1` showed its last sign of life at `sign_ms`.
fn fleet(sign_ms: u64) -> FleetView {
    let mut v = view(vec![
        session("s1", "api", Activity::Working),
        session("s2", "web", Activity::Working),
    ]);
    v.ships[0].sign_ms = Some(sign_ms);
    v
}

/// The cells of `f` in the box of the ship `id`, a few cells round its spot, that are picture.
fn ship_cells(c: &Composer, f: &Frame, id: &str) -> Vec<Option<Cell>> {
    let (_, x, y) = c.positions().iter().find(|p| p.0 == id).unwrap();
    let (col, row) = (u16::try_from(x / 2).unwrap(), u16::try_from(y / 4).unwrap());
    (row - 4..=row + 1)
        .flat_map(|r| (col - 12..=col + 12).map(move |c| f.get(c, r)))
        .collect()
}

#[test]
fn the_sails_and_the_label_turn_in_one_frame_and_a_sign_brings_both_back() {
    let quiet = fleet(NOW_MS - QUIET_AFTER_MS);
    let busy = fleet(NOW_MS - QUIET_AFTER_MS + 1);
    let (mut a, mut b) = (warmed(&quiet), warmed(&busy));
    // Both have shown the ships quiet or not since the sail in, so only this frame tells.
    let (shown, full) = (
        a.compose(&input(&quiet, Some("s1")), 136, 40),
        b.compose(&input(&busy, Some("s1")), 136, 40),
    );
    let says = |f: &Frame| (1..36).any(|r| text(f, r).contains("quiet 10m"));
    assert_eq!((says(&shown), says(&full)), (true, false));
    assert_eq!(a.positions(), b.positions());
    assert_eq!(a.marker(), b.marker());
    assert_ne!(ship_cells(&a, &shown, "s1"), ship_cells(&b, &full, "s1"));
    assert_eq!(ship_cells(&a, &shown, "s2"), ship_cells(&b, &full, "s2"));

    let alive = fleet(NOW_MS + 200);
    let next = ComposeInput {
        now_ms: NOW_MS + 200,
        t_ms: T0 + 200,
        ..input(&alive, Some("s1"))
    };
    // A cell and its inverse look alike, and which one is sent depends on the frame before.
    let screen = |c: &mut Composer| raster(&c.compose(&next, 136, 40), 6, 8);
    assert_eq!(screen(&mut a), screen(&mut b));
}
