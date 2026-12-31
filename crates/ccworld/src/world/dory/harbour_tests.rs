//! Dories at the island: at every berth and anchorage slot, for every rig and both headings, no
//! pixel of a dory lies on what the picture shows as land, quay, breakwater, pier or wharf, at
//! any moment of a trip.

use super::super::canvas::Canvas;
use super::super::effects::ShipFx;
use super::super::fleet_draw::{DrawnShip, ShipDraw, paint_fleet};
use super::super::geo::View;
use super::super::layout::{ANCHORAGE, FISHING, PIER, Slot};
use super::super::ship::{Rig, Sails, ShipLook};
use super::water_tests::{picture_cover, water};
use super::{
    Crew, DRIFT_STEP_MS, DoryPhase, FLEET_DORIES, MAX_DORIES, ROW, SWAY_MS, dory_box, dory_size,
    dory_waters, paint_dories, place_dories, sprite,
};

/// A ship of `rig` lying at `slot`, facing the other way when `mirror`, with every dory in
/// `phase`.
pub(super) fn moored(rig: Rig, slot: Slot, mirror: bool, key: u64, phase: DoryPhase) -> ShipDraw {
    ShipDraw {
        look: ShipLook {
            rig,
            sails: Sails::Set,
            ports_lit: 90,
            ports_red: false,
            flag: None,
            masthead: None,
            seed: key,
        },
        x: slot.x,
        y: slot.y,
        mirror,
        wake: false,
        cable: false,
        phase: 0,
        key,
        fx: ShipFx {
            crew: Crew {
                phases: [phase; MAX_DORIES],
            },
            ..ShipFx::default()
        },
    }
}

/// Every moment of one trip: (phase, scene clock in ms). Lowering and hauling every tenth of a
/// row, fishing at every step of the drift over a whole sway.
pub(super) fn trip() -> Vec<(DoryPhase, u64)> {
    let row = (0..ROW).step_by(100);
    let low = row
        .clone()
        .map(|ms| (DoryPhase::Lowering { ms }, u64::from(ms)));
    let out = (0..SWAY_MS)
        .step_by(usize::try_from(DRIFT_STEP_MS).unwrap_or(1))
        .map(|ms| (DoryPhase::Out, ms));
    let haul = row.map(|ms| (DoryPhase::Hauling { ms }, u64::from(ms) + 3_000));
    low.chain(out).chain(haul).collect()
}

/// What is wrong with the dories of `ship`, whose sprite is at `drawn`, at `ms`: each dory pixel
/// that lies on the picture's `cover`, and any dory left undrawn though open water is in reach.
fn dory_faults(
    (view, cover, c): (&View, &[bool], &mut Canvas),
    ship: &ShipDraw,
    drawn: &DrawnShip,
    ms: u64,
) -> Vec<String> {
    let t = i32::try_from(ms * 256 / 1000).unwrap_or(0);
    let points = paint_dories(c, view, &water(view), ship, drawn, t);
    let mut hits = Vec::new();
    if points.len() != MAX_DORIES {
        hits.push(format!("{} of {MAX_DORIES} dories drawn", points.len()));
    }
    let covered = |x: i32, y: i32| {
        let inside = (0..view.w).contains(&x) && (0..view.h).contains(&y);
        inside && usize::try_from(y * view.w + x).is_ok_and(|i| cover[i])
    };
    for at in points {
        let (x0, y0, x1, y1) = dory_box(view, at);
        let pixel = (y0..=y1)
            .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
            .find(|&(x, y)| covered(x, y));
        if let Some(p) = pixel {
            hits.push(format!("dory at {at:?} covers {p:?}"));
        }
    }
    hits
}

#[test]
fn no_dory_pixel_lies_on_land_or_harbour_works_at_any_berth_at_any_moment() {
    let mut faults = Vec::new();
    let mut checked = 0;
    // Both zooms, and a window larger than 136 x 40, whose picture shows more sea round the
    // island.
    for view in [View::new(1), View::new(2), View::sized(180, 52)] {
        let cover = picture_cover(&view);
        let mut c = Canvas::new(view.w, view.h);
        for (n, slot) in PIER.iter().chain(&ANCHORAGE).enumerate() {
            for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
                for mirror in [false, true] {
                    let key = u64::try_from(n).unwrap_or(0) * 7 + u64::from(mirror) + 1;
                    let aboard = moored(rig, *slot, mirror, key, DoryPhase::Aboard);
                    // Where a ship is drawn at rest does not change with the clock.
                    let drawn = paint_fleet(&mut c, &view, &[aboard], 0)[0];
                    for (phase, ms) in trip() {
                        let ship = moored(rig, *slot, mirror, key, phase);
                        checked += 1;
                        let ground = (&view, &cover[..], &mut c);
                        for hit in dory_faults(ground, &ship, &drawn, ms) {
                            faults.push(format!(
                                "{}x{} berth {n} {rig:?} mirror {mirror} {phase:?} t{ms}: {hit}",
                                view.w, view.h
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 0);
    assert!(
        faults.is_empty(),
        "{} dories on land or harbour works, first: {:#?}",
        faults.len(),
        &faults[..faults.len().min(8)]
    );
}

#[test]
fn the_first_dories_of_a_ship_never_leave_their_waters_and_their_glow_stays_there() {
    for view in [View::new(1), View::sized(204, 60)] {
        let water = water(&view);
        let mut c = Canvas::new(view.w, view.h);
        for (n, slot) in FISHING.iter().take(6).enumerate() {
            let key = u64::try_from(n).unwrap() + 3;
            let rig = [Rig::Ship, Rig::Brig, Rig::Sloop][n % 3];
            let aboard = moored(rig, *slot, false, key, DoryPhase::Aboard);
            let drawn = paint_fleet(&mut c, &view, std::slice::from_ref(&aboard), 0)[0];
            assert_eq!(dory_waters(&view, &water, &aboard, 0), None);
            for count in [2, FLEET_DORIES] {
                let all = dory_waters(&view, &water, &aboard, count).unwrap();
                // Two fish close by on either side, and nobody needs more for them.
                let middle = view.to_screen(slot.x, slot.y).0;
                let reach = (all.x1 - middle).max(middle - all.x0);
                assert!(count > 2 || reach <= 28 * view.k + 14, "slot {n}: {reach}");
                for (phase, ms) in trip() {
                    let ship = moored(rig, *slot, false, key, phase);
                    let t = i32::try_from(ms * 256 / 1000).unwrap();
                    for dory in &place_dories(&view, &water, &ship, &drawn, t)[..count] {
                        let glow = sprite::glow_reach(dory_size(&view));
                        let (x0, y0, x1, y1) = dory_box(&view, dory.at);
                        let inside = all.x0 <= x0 - glow && x1 + glow <= all.x1;
                        let level = all.y0 <= y0 && y1 <= all.y1;
                        assert!(inside && level, "slot {n} {phase:?} {ms}: {dory:?} {all:?}");
                    }
                }
            }
        }
    }
}
