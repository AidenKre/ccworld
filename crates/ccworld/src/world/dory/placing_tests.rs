//! Where dories are drawn and what is left out: off the sea rows and aboard, and the exact
//! spot and drift of one.

use super::super::geo::View;
use super::super::ship::{Rig, hull_len};
use super::tests::{at_ms, black, dories, drawn_for, ship};
use super::water_tests::water;
use super::{DoryPhase, drift, paint_dories, spot};

const BLACK: ccworld_term::Rgb = ccworld_term::Rgb::new(0, 0, 0);

#[test]
fn a_dory_off_the_sea_rows_is_not_drawn() {
    let view = View::new(2);
    let mut s = ship(0, 4);
    s.y = 400 << 8;
    assert_eq!(dories(&view, &mut s, DoryPhase::Out, 0).len(), 0);
    s.y = -200 << 8;
    assert_eq!(dories(&view, &mut s, DoryPhase::Out, 0).len(), 0);
}

#[test]
fn aboard_dories_draw_nothing() {
    let view = View::new(2);
    let s = ship(0, 4);
    let mut c = black(&view);
    let pts = paint_dories(&mut c, &view, &water(&view), &s, &drawn_for(&view, &s), 0);
    assert_eq!(pts.len(), 0);
    assert!(c.pixels().iter().all(|p| *p == BLACK));
}

#[test]
fn one_spot_and_one_drift_are_pinned_exactly() {
    assert_eq!(spot(5, 2, hull_len(Rig::Ship)), (9728, 4608, false));
    assert_eq!(drift(2, 1_600), (-495, -56));
    assert_eq!(drift(2, 1_999), drift(2, 1_600));
}

#[test]
fn a_fishing_dory_is_painted_at_its_spot_plus_its_drift() {
    let view = View::new(1);
    let mut s = ship(0, 5);
    let p = dories(&view, &mut s, DoryPhase::Out, at_ms(1_600))[0];
    assert_eq!(p, (155, 120));
}
