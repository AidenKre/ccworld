//! Where the berths lie against the drawn docks, in pixels, at both pixel multipliers and in a
//! bigger window: a hull on the near side of its dock a pixel or two from it, a ship on the far
//! side with its mastheads just clear of it, and no two hulls meeting. Must not know:
//! sessions, which area wants which ships.

use std::collections::BTreeSet;

use super::super::{ANCHORAGE, CALM, PIER, Slot};
use crate::world::geo::{CX, LandMask, View};
use crate::world::ship::{Rig, Sails, ShipLook, hull_len, ship_sprite_unflagged};
use crate::world::shore::{WHARVES, mole_pixels, wharf_pixels};

/// Every vessel.
const RIGS: [Rig; 3] = [Rig::Ship, Rig::Brig, Rig::Sloop];

/// The views the scene is drawn in: both pixel multipliers, and a window of 204 x 60 cells.
fn views() -> [View; 3] {
    [View::new(1), View::new(2), View::sized(204, 60)]
}

/// The pixels of a ship of `rig` at rest at `slot`, as the scene draws it, from its keel up to
/// `rows` rows high (`i32::MAX` for the whole ship).
fn body(view: &View, rig: Rig, slot: &Slot, rows: i32) -> Vec<(i32, i32)> {
    let look = ShipLook {
        rig,
        sails: Sails::Furled,
        ports_lit: 0,
        ports_red: false,
        flag: None,
        masthead: None,
        seed: 1,
    };
    let made = ship_sprite_unflagged(view.len(hull_len(rig), 9), &look);
    let sprite = if slot.mirror {
        made.sprite.flip_h()
    } else {
        made.sprite
    };
    let (w, h) = (sprite.width(), sprite.height());
    let (sx, rest) = view.to_screen(slot.x, slot.y);
    let mid = 3 + made.len / 2;
    let left = sx - if slot.mirror { w - 1 - mid } else { mid };
    (h.saturating_sub(rows).max(0)..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| sprite.get(x, y).is_some())
        .map(|(x, y)| (left + x, rest - (h - 1) + y))
        .collect()
}

/// The lowest four rows of the ship: every rig's hull is at least that deep, and the rows
/// above are masts and sails.
fn hull(view: &View, rig: Rig, slot: &Slot) -> Vec<(i32, i32)> {
    body(view, rig, slot, 4)
}

/// The least distance, in whole pixels either way, between a pixel of `ship` and one of the
/// dock: 0 where they share one, 1 where they touch, 2 with a pixel of water between.
fn gap(ship: &[(i32, i32)], dock: &BTreeSet<(i32, i32)>) -> i32 {
    dock.iter()
        .flat_map(|d| {
            ship.iter()
                .map(|p| (d.0 - p.0).abs().max((d.1 - p.1).abs()))
        })
        .min()
        .unwrap_or(i32::MAX)
}

/// The dock each berth of both docks is tied to, in `view`'s pixels.
fn docks(view: &View) -> Vec<(Slot, BTreeSet<(i32, i32)>)> {
    let mole = mole_pixels(view, &LandMask::new(view));
    let wharves: Vec<_> = WHARVES.iter().map(|&w| wharf_pixels(view, w)).collect();
    CALM.iter()
        .map(|s| (*s, mole.clone()))
        .chain(
            PIER.iter()
                .map(|s| (*s, wharves[usize::from(s.x > CX)].clone())),
        )
        .collect()
}

/// "A pixel or two" is at most two pixels of water between hull and dock, so a hull at rest
/// is 1 (touching) to 3 pixels away by `gap`, and the bob of the swell, a row either way,
/// never takes it more than a row onto the dock.
#[test]
fn a_hull_on_the_near_side_lies_a_pixel_or_two_from_its_dock() {
    for view in views() {
        for (slot, dock) in docks(&view).iter().filter(|(s, _)| s.label_above) {
            for rig in RIGS {
                let apart = gap(&hull(&view, rig, slot), dock);
                assert!(
                    (1..=3).contains(&apart),
                    "k{} {}x{} {rig:?} {slot:?}: {apart} pixels",
                    view.k,
                    view.w,
                    view.h
                );
            }
        }
    }
}

/// A ship on the far side hangs off its dock: no rig's masthead reaches it, and the tallest,
/// the three-master's, stands within two pixels of water of it in the smallest window, as in
/// the picture the owner chose. At the fine zoom a ship is less than twice as tall, so the
/// water between grows.
#[test]
fn a_ship_on_the_far_side_has_its_mastheads_just_below_its_dock() {
    for view in views() {
        for (slot, dock) in docks(&view).iter().filter(|(s, _)| !s.label_above) {
            for rig in RIGS {
                let apart = gap(&body(&view, rig, slot, i32::MAX), dock);
                let room = match (rig, view.k) {
                    (Rig::Ship, 1) => 2..=3,
                    (Rig::Ship, _) => 2..=10,
                    _ => 2..=i32::MAX,
                };
                assert!(
                    room.contains(&apart),
                    "k{} {}x{} {rig:?} {slot:?}: {apart} pixels",
                    view.k,
                    view.w,
                    view.h
                );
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
        .chain(&PIER)
        .chain(&ANCHORAGE)
        .copied()
        .collect();
    for view in [View::new(1), View::new(2)] {
        let boxes: Vec<Vec<(i32, i32, i32, i32)>> = slots
            .iter()
            .map(|s| {
                RIGS.iter()
                    .map(|&rig| bounds(&hull(&view, rig, s)))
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
