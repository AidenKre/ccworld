//! Dories at the window's edges (issue #280): at every slot a ship can take, for every rig and
//! both headings, with every dory a ship can have, no pixel of a dory, its lantern or its glow
//! lies outside the picture at any moment of a trip, in any window size, and every dory is still
//! drawn.

use std::thread;

use super::super::canvas::Canvas;
use super::super::fleet_draw::paint_fleet;
use super::super::geo::View;
use super::super::layout::{ANCHORAGE, PIER, Slot, fishing_slots};
use super::super::ship::Rig;
use super::harbour_tests::moored;
use super::sprite::glow_reach;
use super::{
    DRIFT_STEP_MS, DoryPhase, MAX_DORIES, ROW, SWAY_MS, Water, dory_box, dory_size, paint_dories,
};

/// Every pixel a dory placed at `at` can paint: its box, and its lantern's glow, which reaches
/// past the bow on either side the bow points.
fn painted_box(view: &View, at: (i32, i32)) -> (i32, i32, i32, i32) {
    let (x0, y0, x1, y1) = dory_box(view, at);
    let g = glow_reach(dory_size(view));
    (x0 - g, y0 - g, x1 + g, y1 + g)
}

/// Every moment of a trip: lowering and hauling every `row_step` milliseconds and at the last,
/// fishing at every step of the drift over a whole sway.
fn moments(row_step: usize) -> Vec<(DoryPhase, u64)> {
    let row: Vec<u16> = (0..ROW).step_by(row_step).chain([ROW - 1]).collect();
    let low = row
        .iter()
        .map(|&ms| (DoryPhase::Lowering { ms }, u64::from(ms)));
    let out = (0..SWAY_MS)
        .step_by(usize::try_from(DRIFT_STEP_MS).unwrap_or(1))
        .map(|ms| (DoryPhase::Out, ms));
    let haul = row
        .iter()
        .map(|&ms| (DoryPhase::Hauling { ms }, u64::from(ms) + 3_000));
    low.chain(out).chain(haul).collect()
}

/// Every slot a ship can take in `view`: the fishing grounds as spread for it, the anchorage
/// and the berths.
fn every_slot(view: &View) -> Vec<Slot> {
    let mut slots = fishing_slots(view).to_vec();
    slots.extend(ANCHORAGE);
    slots.extend(PIER);
    slots
}

/// What is wrong with the dories of every ship that can lie in `view`, at `moments`: each dory
/// that reaches outside the picture, and each moment fewer than every dory is drawn.
fn edge_faults(view: &View, moments: &[(DoryPhase, u64)]) -> Vec<String> {
    let mut faults = Vec::new();
    let water = Water::for_view(view);
    let mut ground = Canvas::new(view.w, view.h);
    // Where a dory is drawn does not depend on the canvas, so the dories go on a tiny one.
    let mut tiny = Canvas::new(1, 1);
    for (n, slot) in every_slot(view).iter().enumerate() {
        for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
            for mirror in [false, true] {
                // A dory's spot does not depend on the heading, so both headings share a key and
                // the plans worked out for the first.
                let key = u64::try_from(n).unwrap_or(0) * 7 + 1;
                let aboard = moored(rig, *slot, mirror, key, DoryPhase::Aboard);
                let drawn = paint_fleet(&mut ground, view, &[aboard], 0)[0];
                let before = faults.len();
                for &(phase, ms) in moments {
                    let ship = moored(rig, *slot, mirror, key, phase);
                    let t = i32::try_from(ms * 256 / 1000).unwrap_or(0);
                    let points = paint_dories(&mut tiny, view, &water, &ship, &drawn, t);
                    let at = || {
                        format!(
                            "{}x{} k{} slot {n} {rig:?} mirror {mirror} {phase:?} t{ms}",
                            view.w, view.h, view.k
                        )
                    };
                    if points.len() != MAX_DORIES {
                        faults.push(format!("{}: {} dories drawn", at(), points.len()));
                    }
                    let out = points.iter().map(|&p| (p, painted_box(view, p))).find(
                        |&(_, (x0, y0, x1, y1))| x0 < 0 || y0 < 0 || x1 >= view.w || y1 >= view.h,
                    );
                    if let Some((p, (x0, _, x1, _))) = out {
                        faults.push(format!("{}: dory at {p:?} reaches {x0}..={x1}", at()));
                    }
                    // One fault is enough to name a ship; the rest of its trip adds nothing.
                    if faults.len() > before {
                        break;
                    }
                }
            }
        }
    }
    faults
}

/// The window sizes swept, in cells: every seventh width from 137 to 200 columns, each at 40
/// rows and at a height from 60 to 130 rows that changes with the width, and 136 columns at 60
/// and 130 rows. The outer column of fishing slots lies nearest the side edge in the narrower
/// of these, before it has moved out. Four far bigger windows follow, so that no size above the
/// sweep is left out.
fn sweep() -> Vec<View> {
    let wide = (137..=200)
        .step_by(7)
        .zip((60..=130).step_by(10).cycle())
        .flat_map(|(c, r)| [(c, 40), (c, r)]);
    wide.chain([(136, 60), (136, 130)])
        .chain([(137, 43), (273, 81), (400, 130), (500, 200)])
        .map(|(c, r)| View::sized(c, r))
        .collect()
}

/// `edge_faults` for every view, on all the machine's threads.
fn all_faults(views: &[View], moments: &[(DoryPhase, u64)]) -> Vec<String> {
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let per = views.len().div_ceil(threads).max(1);
    thread::scope(|s| {
        let jobs: Vec<_> = views
            .chunks(per)
            .map(|part| {
                s.spawn(move || {
                    part.iter()
                        .flat_map(|v| edge_faults(v, moments))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        jobs.into_iter()
            .flat_map(|j| {
                j.join()
                    .unwrap_or_else(|_| vec!["a sweep thread panicked".into()])
            })
            .collect()
    })
}

#[test]
fn a_dory_painted_anywhere_stays_inside_its_painted_box() {
    for view in [View::new(1), View::new(2)] {
        for right in [false, true] {
            let mut c = Canvas::new(80, 80);
            let blank = c.pixels().to_vec();
            let at = (30, 40);
            super::paint_dory(&mut c, at, right, dory_size(&view));
            let (x0, y0, x1, y1) = painted_box(&view, at);
            let mut changed = 0;
            for (i, (p, b)) in c.pixels().iter().zip(&blank).enumerate() {
                if p != b {
                    let (x, y) = (
                        i32::try_from(i % 80).unwrap_or(0),
                        i32::try_from(i / 80).unwrap_or(0),
                    );
                    changed += 1;
                    assert!(
                        (x0..=x1).contains(&x) && (y0..=y1).contains(&y),
                        "k{} right {right}: ({x}, {y}) outside {x0}..={x1}, {y0}..={y1}",
                        view.k
                    );
                }
            }
            assert!(changed > 20, "{changed} pixels painted");
        }
    }
}

#[test]
fn no_dory_reaches_outside_the_picture_at_136_by_40_at_any_moment() {
    let faults = all_faults(&[View::new(1), View::new(2)], &moments(10));
    assert!(
        faults.is_empty(),
        "{} faults, first: {:#?}",
        faults.len(),
        &faults[..faults.len().min(8)]
    );
}

#[test]
fn no_dory_reaches_outside_the_picture_in_any_window_size() {
    let views = sweep();
    assert_eq!(views.len(), 26);
    let faults = all_faults(&views, &moments(50));
    assert!(
        faults.is_empty(),
        "{} faults, first: {:#?}",
        faults.len(),
        &faults[..faults.len().min(8)]
    );
}
