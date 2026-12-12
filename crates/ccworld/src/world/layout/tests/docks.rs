//! The two docks: where their berths lie and in what order they fill, and the anchorage as the
//! queue for them. Must not know: sessions, how a berth is drawn.

use super::super::{ANCHORAGE, Area, CALM, FISHING, Layout, PIER, Slot};
use super::{call, ids};
use crate::world::fixed::fx;

/// Each berth as (x, waterline in 1/256 units, label above).
fn spots(table: &[Slot]) -> Vec<(i32, i32, bool)> {
    table
        .iter()
        .map(|s| (s.x / 256, s.y, s.label_above))
        .collect()
}

#[test]
fn the_docks_fill_in_the_order_of_the_picture() {
    let (near, far) = (fx(125) + 64, fx(169) + 128);
    // The gray dock: the island side from the shore end east, then the outer side.
    assert_eq!(
        spots(&CALM),
        [
            (118, near, true),
            (159, near, true),
            (200, near, true),
            (118, far, false),
            (159, far, false),
            (200, far, false),
        ]
    );
    // The wooden docks: west top, east top, west bottom, east bottom.
    let (top, bottom) = (fx(73) + 64, fx(113) + 128);
    assert_eq!(
        spots(&PIER),
        [
            (53, top, true),
            (228, top, true),
            (53, bottom, false),
            (228, bottom, false),
        ]
    );
}

#[test]
fn done_and_blocked_ships_never_share_a_dock_and_the_rest_wait_offshore() {
    let ids = ids(12);
    let mut areas = vec![Some(Area::Calm); 7];
    areas.extend([Some(Area::Pier); 5]);
    let mut l = Layout::new();
    let got = call(&mut l, &ids, &areas);
    assert_eq!(got[..6], CALM.map(Some));
    assert_eq!(got[7..11], PIER.map(Some));
    // The seventh done ship and the fifth blocked one wait, in the order they came.
    assert_eq!((got[6], got[11]), (Some(ANCHORAGE[0]), Some(ANCHORAGE[1])));
    assert_eq!(l.held(&ids[6]), Some((Area::Anchorage, 0)));
}

#[test]
fn a_ship_waits_offshore_only_while_its_own_dock_is_full() {
    let ids = ids(8);
    let mut areas = vec![Some(Area::Calm); 7];
    let mut l = Layout::new();
    let got = call(&mut l, &ids[..7], &areas);
    assert_eq!(got[6], Some(ANCHORAGE[0]));
    // A blocked ship finds the wooden docks empty: it does not join the queue for the gray one.
    areas.push(Some(Area::Pier));
    assert_eq!(call(&mut l, &ids, &areas)[7], Some(PIER[0]));
}

#[test]
fn a_freed_berth_goes_to_the_last_ship_to_wait_for_that_dock_and_leaves_no_gap() {
    let ids = ids(9);
    let mut areas = vec![Some(Area::Calm); 8];
    areas.push(Some(Area::Pier));
    let mut l = Layout::new();
    let first = call(&mut l, &ids, &areas);
    assert_eq!(first[6..], [ANCHORAGE[0], ANCHORAGE[1], PIER[0]].map(Some));
    // Gray berth 3 frees: the done ship waiting at the higher anchorage number takes it, so
    // nobody else moves.
    areas[2] = Some(Area::Fishing);
    let after = call(&mut l, &ids, &areas);
    assert_eq!(after[7], Some(CALM[2]));
    assert_eq!(after[6], Some(ANCHORAGE[0]));
    let others = [0, 1, 3, 4, 5, 8];
    assert_eq!(others.map(|i| after[i]), others.map(|i| first[i]));
}

#[test]
fn every_berth_that_frees_in_one_call_is_taken_by_a_ship_waiting_for_it() {
    let ids = ids(9);
    let mut areas = vec![Some(Area::Pier); 7];
    let mut l = Layout::new();
    let _ = call(&mut l, &ids[..7], &areas);
    // Two blocked ships go back to work at once; a done ship arrives in the same call.
    areas[0] = Some(Area::Fishing);
    areas[1] = Some(Area::Fishing);
    areas.push(Some(Area::Calm));
    let got = call(&mut l, &ids[..8], &areas);
    // The last to wait takes the lowest berth; the first to wait stays, the only one left.
    let want = [PIER[2], PIER[3], ANCHORAGE[0], PIER[1], PIER[0], CALM[0]];
    assert_eq!(got[2..], want.map(Some));
}

#[test]
fn a_waiting_ship_goes_only_to_its_own_dock() {
    let ids = ids(12);
    let mut areas = vec![Some(Area::Pier); 5];
    areas.extend([Some(Area::Calm); 7]);
    let mut l = Layout::new();
    let first = call(&mut l, &ids, &areas);
    // The blocked ship waits at the lower number, the done one at the higher.
    assert_eq!(
        (first[4], first[11]),
        (Some(ANCHORAGE[0]), Some(ANCHORAGE[1]))
    );
    // A gray berth frees: the done ship takes it although the blocked one waited longer.
    areas[5] = Some(Area::Fishing);
    let after = call(&mut l, &ids, &areas);
    assert_eq!(after[11], Some(CALM[0]));
    assert_eq!(after[4], Some(ANCHORAGE[0]));
}

#[test]
fn a_waiting_ship_that_errs_keeps_its_place_until_it_is_sent_again() {
    let ids = ids(7);
    let mut areas = vec![Some(Area::Calm); 7];
    let mut l = Layout::new();
    let _ = call(&mut l, &ids, &areas);
    // The waiting ship errs as a gray berth frees: it stays where it is, and the gap closes.
    areas[6] = None;
    areas[0] = Some(Area::Fishing);
    let got = call(&mut l, &ids, &areas);
    assert_eq!(got[6], Some(ANCHORAGE[0]));
    assert_eq!(got[5], Some(CALM[0]));
    // Stopped again, it takes the berth that is still free.
    areas[6] = Some(Area::Calm);
    assert_eq!(call(&mut l, &ids, &areas)[6], Some(CALM[5]));
}

#[test]
fn a_waiting_ship_sent_elsewhere_leaves_the_anchorage() {
    let ids = ids(7);
    let mut areas = vec![Some(Area::Calm); 7];
    let mut l = Layout::new();
    let _ = call(&mut l, &ids, &areas);
    areas[6] = Some(Area::Pier);
    assert_eq!(call(&mut l, &ids, &areas)[6], Some(PIER[0]));
    assert_eq!(l.held(&ids[6]), Some((Area::Pier, 0)));
}

#[test]
fn only_the_docks_send_their_overflow_to_the_anchorage() {
    let ids = ids(13);
    let got = call(&mut Layout::new(), &ids, &[Some(Area::Fishing); 13]);
    assert_eq!(got[..12], FISHING.map(Some));
    assert_eq!(got[12], None);
}

#[test]
fn a_waiting_ship_sent_to_the_other_full_dock_keeps_its_place_in_the_anchorage() {
    let ids = ids(13);
    let mut areas = vec![Some(Area::Calm); 8];
    areas.extend([Some(Area::Pier); 5]);
    let mut l = Layout::new();
    let first = call(&mut l, &ids, &areas);
    assert_eq!(first[6..8], [ANCHORAGE[0], ANCHORAGE[1]].map(Some));
    assert_eq!(first[12], Some(ANCHORAGE[2]));
    // The first done ship to wait is now blocked, and the first done one goes back to work:
    // it waits on at its number, and the other takes the gray berth.
    areas[6] = Some(Area::Pier);
    areas[0] = Some(Area::Fishing);
    let after = call(&mut l, &ids, &areas);
    assert_eq!(after[6], Some(ANCHORAGE[0]));
    assert_eq!(after[7], Some(CALM[0]));
    assert_eq!(after[12], Some(ANCHORAGE[1]));
    assert_eq!(l.held(&ids[6]), Some((Area::Anchorage, 0)));
    // A wooden berth frees: it goes to the ship that has waited for one from the start.
    areas[8] = Some(Area::Fishing);
    let last = call(&mut l, &ids, &areas);
    assert_eq!(last[12], Some(PIER[0]));
    assert_eq!(last[6], Some(ANCHORAGE[0]));
}
