//! Where the berths lie against the drawn docks, in pixels, at both pixel multipliers and in a
//! bigger window: each hull a pixel or two from its dock and never on it, and no two hulls
//! meet. Must not know: sessions, which area wants which ships.

use std::collections::BTreeSet;

use super::super::{ANCHORAGE, CALM, Slot, URGENT};
use super::dist_to_segment;
use crate::world::fixed::{Fx, fx};
use crate::world::geo::{CX, LandMask, View};
use crate::world::ship::{Rig, Sails, ShipLook, hull_len, ship_sprite_unflagged};
use crate::world::shore::{BREAKWATER, WHARVES, mole_pixels, wharf_pixels};

/// Every vessel.
const RIGS: [Rig; 3] = [Rig::Ship, Rig::Brig, Rig::Sloop];

/// The views the scene is drawn in: both pixel multipliers, and a window of 204 x 60 cells.
fn views() -> [View; 3] {
    [View::new(1), View::new(2), View::sized(204, 60)]
}

/// The lowest four rows of the hull of a ship of `rig` at rest at `slot`, facing the way
/// `mirror` says, as the pixels the scene draws. Every rig's hull is at least that deep, and the
/// rows above are masts and sails.
fn hull(view: &View, rig: Rig, mirror: bool, slot: &Slot) -> Vec<(i32, i32)> {
    let look = ShipLook {
        rig,
        sails: Sails::Set,
        ports_lit: 0,
        ports_red: false,
        flag: None,
        masthead: None,
        seed: 1,
    };
    let made = ship_sprite_unflagged(view.len(hull_len(rig), 9), &look);
    let sprite = if mirror {
        made.sprite.flip_h()
    } else {
        made.sprite
    };
    let (w, h) = (sprite.width(), sprite.height());
    // The hull's columns are those the keel touches, as the scene counts them.
    let keel = |x: i32| sprite.get(x, h - 1).or(sprite.get(x, h - 2)).is_some();
    let cols: Vec<i32> = (0..w).filter(|&x| keel(x)).collect();
    let (first, last) = (cols[0], cols[cols.len() - 1]);
    let (sx, rest) = view.to_screen(slot.x, slot.y);
    let mid = 3 + made.len / 2;
    let left = sx - if mirror { w - 1 - mid } else { mid };
    (h - 4..h)
        .flat_map(|y| (first..=last).map(move |x| (x, y)))
        .filter(|&(x, y)| sprite.get(x, y).is_some())
        .map(|(x, y)| (left + x, rest - (h - 1) + y))
        .collect()
}

/// The least distance, in whole pixels either way, between a pixel of the hull and one of the
/// dock: 0 where they share one, 1 where they touch, 2 with a pixel of water between.
fn gap(hull: &[(i32, i32)], dock: &BTreeSet<(i32, i32)>) -> i32 {
    let (lo, hi) = (
        hull.iter().map(|p| p.0).min().unwrap_or(0) - 4,
        hull.iter().map(|p| p.0).max().unwrap_or(0) + 4,
    );
    dock.iter()
        .filter(|p| (lo..=hi).contains(&p.0))
        .flat_map(|d| {
            hull.iter()
                .map(|h| (d.0 - h.0).abs().max((d.1 - h.1).abs()))
        })
        .min()
        .unwrap_or(i32::MAX)
}

#[test]
fn every_berth_lies_against_the_dock_it_is_assigned_to_and_nearer_it_than_the_other() {
    let wharf = |s: &Slot| {
        WHARVES
            .iter()
            .map(|&(x0, x1, y)| dist_to_segment(s, (x0, y), (x1, y)))
            .min()
            .unwrap_or(Fx::MAX)
    };
    let mole = |s: &Slot| {
        BREAKWATER
            .windows(2)
            .map(|w| dist_to_segment(s, w[0], w[1]))
            .min()
            .unwrap_or(Fx::MAX)
    };
    for s in &CALM {
        assert!(mole(s) <= fx(8) && mole(s) < wharf(s), "{s:?}");
    }
    for s in &URGENT {
        assert!(wharf(s) <= fx(8) && wharf(s) < mole(s), "{s:?}");
    }
}

/// "Within two pixels" is at most two pixels of water between hull and dock, so a hull at rest
/// is 1 (touching) to 3 pixels away by `gap`, and the bob of the swell, a row either way,
/// never takes it more than a row onto the dock.
#[test]
fn a_berthed_hull_is_within_two_pixels_of_its_dock_and_not_on_it() {
    for view in views() {
        let mask = LandMask::new(&view);
        let mole = mole_pixels(&view, &mask);
        let wharves: Vec<_> = WHARVES.iter().map(|&w| wharf_pixels(&view, w)).collect();
        let berths = CALM
            .iter()
            .map(|s| (s, &mole))
            .chain(URGENT.iter().map(|s| (s, &wharves[usize::from(s.x > CX)])));
        for (slot, dock) in berths {
            for rig in RIGS {
                for mirror in [false, true] {
                    let apart = gap(&hull(&view, rig, mirror, slot), dock);
                    assert!(
                        (1..=3).contains(&apart),
                        "k{} {}x{} {rig:?} mirror {mirror} {slot:?}: {apart} pixels",
                        view.k,
                        view.w,
                        view.h
                    );
                }
            }
        }
    }
}

/// The box of a hull: left, top, right, bottom.
fn bounds(hull: &[(i32, i32)]) -> (i32, i32, i32, i32) {
    let xs = hull.iter().map(|p| p.0);
    let ys = hull.iter().map(|p| p.1);
    (
        xs.clone().min().unwrap_or(0),
        ys.clone().min().unwrap_or(0),
        xs.max().unwrap_or(0),
        ys.max().unwrap_or(0),
    )
}

#[test]
fn no_two_hulls_at_the_docks_or_in_the_anchorage_meet_whatever_their_rigs() {
    let slots: Vec<Slot> = CALM
        .iter()
        .chain(&URGENT)
        .chain(&ANCHORAGE)
        .copied()
        .collect();
    for view in [View::new(1), View::new(2)] {
        let boxes: Vec<Vec<(i32, i32, i32, i32)>> = slots
            .iter()
            .map(|s| {
                RIGS.iter()
                    .map(|&rig| bounds(&hull(&view, rig, s.mirror, s)))
                    .collect()
            })
            .collect();
        for (i, a) in boxes.iter().enumerate() {
            for (j, b) in boxes.iter().enumerate().skip(i + 1) {
                for (&p, &q) in a.iter().flat_map(|p| b.iter().map(move |q| (p, q))) {
                    let apart = p.2 < q.0 || q.2 < p.0 || p.3 < q.1 || q.3 < p.1;
                    assert!(
                        apart,
                        "k{}: slots {:?} and {:?}",
                        view.k, slots[i], slots[j]
                    );
                }
            }
        }
    }
}
