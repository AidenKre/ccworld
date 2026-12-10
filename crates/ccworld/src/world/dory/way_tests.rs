//! The ways dories take near obstacles: a blocked spot moves to open water, a way runs round the
//! breakwater's tip, the open sea is as it always was, and a ship with no water in reach keeps
//! its dories out of sight for the whole trip.

use super::super::fixed::Fx;
use super::super::geo::View;
use super::super::layout::Slot;
use super::super::ship::{Rig, hull_len};
use super::harbour_tests::{moored, trip};
use super::plan::{Plan, Way, drift_room, plans};
use super::tests::{black, drawn_for, ship};
use super::water::clear;
use super::water_tests::{from_cover, picture_cover, water};
use super::{
    DoryPhase, MAX_DORIES, dory_box, dory_rest_points, drift, half_width, lerp, paint_dories, spot,
};

/// Whether any pixel of the box lies on the picture's cover.
fn on_cover(view: &View, cover: &[bool], (x0, y0, x1, y1): (i32, i32, i32, i32)) -> bool {
    (y0..=y1).any(|y| {
        (x0..=x1).any(|x| {
            (0..view.w).contains(&x)
                && (0..view.h).contains(&y)
                && usize::try_from(y * view.w + x).is_ok_and(|i| cover[i])
        })
    })
}

/// Whether two inclusive boxes share a pixel.
fn meet(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 <= b.2 && b.0 <= a.2 && a.1 <= b.3 && b.1 <= a.3
}

/// The plan of every dory, each of which must have one.
fn every_plan(view: &View, s: &super::super::fleet_draw::ShipDraw) -> Vec<Plan> {
    plans(view, &water(view), s)
        .iter()
        .map(|p| p.clone().expect("open water is in reach"))
        .collect()
}

#[test]
fn a_blocked_spot_moves_to_open_water_clear_of_the_ship_and_the_other_dories() {
    // A brig just south of the breakwater: the dories of its upper row would sit on the stone.
    let view = View::new(2);
    let cover = picture_cover(&view);
    let s = ship(0, 3);
    let hull = hull_len(Rig::Brig);
    let all = every_plan(&view, &s);
    let rest = |off: (Fx, Fx)| view.to_screen(s.x + off.0, s.y + off.1);
    let mut moved = 0;
    for (j, p) in all.iter().enumerate() {
        let (ux, uy, right) = spot(s.key, j, hull);
        // Blocked: the picture lies under it somewhere in the room its drift takes.
        let (x0, y0, x1, y1) = dory_box(&view, rest((ux, uy)));
        let (rx, ry) = drift_room(&view);
        let blocked = on_cover(&view, &cover, (x0 - rx, y0 - ry, x1 + rx, y1 + ry));
        assert_eq!(p.off != (ux, uy), blocked, "dory {j}");
        assert_eq!(p.right, right, "dory {j} keeps its bow");
        assert!(
            !on_cover(&view, &cover, dory_box(&view, rest(p.off))),
            "{j}"
        );
        if blocked {
            moved += 1;
            let (sx, wl) = view.to_screen(s.x, s.y);
            let half = view.len(half_width(hull), 5);
            let b = dory_box(&view, rest(p.off));
            assert!(
                !meet(b, (sx - half, 0, sx + half, wl + 8)),
                "{j} on its ship"
            );
        }
    }
    assert_eq!(moved, 3);
    let boxes: Vec<_> = all
        .iter()
        .map(|p| {
            let (x0, y0, x1, y1) = dory_box(&view, rest(p.off));
            let (rx, ry) = drift_room(&view);
            (x0 - rx, y0 - ry, x1 + rx, y1 + ry)
        })
        .collect();
    for (i, a) in boxes.iter().enumerate() {
        for (j, b) in boxes.iter().enumerate().skip(i + 1) {
            assert!(!meet(*a, *b), "dories {i} and {j} meet: {a:?} {b:?}");
        }
    }
}

#[test]
fn a_way_runs_round_the_breakwaters_tip_on_open_water_at_every_step() {
    // A brig in the harbour by the tip: the spot of its last dory lies south of the breakwater.
    let view = View::new(2);
    let at = Slot {
        x: 190 << 8,
        y: 120 << 8,
        mirror: false,
        label_above: false,
        row: 0,
    };
    let s = moored(Rig::Brig, at, false, 5, DoryPhase::Out);
    let p = every_plan(&view, &s).swap_remove(11);
    let usual = spot(5, 11, hull_len(Rig::Brig));
    assert_eq!(p.off, (usual.0, usual.1));
    let Way::Round(way) = &p.way else {
        panic!("the straight row crosses the breakwater");
    };
    let (tip_x, mole_y) = view.to_screen(242 << 8, 131 << 8);
    let (first, last) = (way[0], way[way.len() - 1]);
    assert!(first.1 < mole_y && last.1 > mole_y, "{first:?} {last:?}");
    assert!(way.iter().any(|q| q.0 > tip_x), "it goes round the tip");
    assert_eq!(last, view.to_screen(s.x + p.off.0, s.y + p.off.1));
    for w in way.windows(2) {
        let step = ((w[1].0 - w[0].0).abs(), (w[1].1 - w[0].1).abs());
        assert!(step.0 <= 1 && step.1 <= 1, "{w:?}");
    }
    assert!(
        way.iter()
            .all(|&q| clear(&view, &water(&view), q, drift_room(&view)))
    );
    let drawn = drawn_for(&view, &s);
    let mut one = s.clone();
    one.fx.crew.phases = [DoryPhase::Aboard; MAX_DORIES];
    one.fx.crew.phases[11] = DoryPhase::Lowering { ms: 1_000 };
    let mid = paint_dories(&mut black(&view), &view, &water(&view), &one, &drawn, 0);
    assert_eq!(mid, vec![way[(way.len() - 1) / 2]]);
}

#[test]
fn on_the_open_sea_every_dory_is_where_it_always_was() {
    for k in [1, 2] {
        let view = View::new(k);
        // Points of open water seen at both zooms, clear of the island, the skerries and the
        // edges of the picture by more than a row of dories.
        let open = [
            (30, 20, false),
            (140, 20, true),
            (20, 160, false),
            (270, 30, true),
        ];
        for (n, &(x, y, mirror)) in open.iter().enumerate() {
            let slot = Slot {
                x: x << 8,
                y: y << 8,
                mirror,
                label_above: false,
                row: 0,
            };
            let key = u64::try_from(n).unwrap_or(0) + 40;
            let s = moored(Rig::Ship, slot, mirror, key, DoryPhase::Out);
            let drawn = drawn_for(&view, &s);
            let hull = hull_len(Rig::Ship);
            let half = view.len(half_width(hull), 5);
            for p in every_plan(&view, &s) {
                assert_eq!(p.way, Way::Straight);
            }
            for (phase, ms) in trip() {
                let mut one = s.clone();
                one.fx.crew.phases = [phase; MAX_DORIES];
                let t = i32::try_from(ms * 256 / 1000).unwrap_or(0);
                let got = paint_dories(&mut black(&view), &view, &water(&view), &one, &drawn, t);
                // The scene clock reaches the dories in 1/256 s.
                let clock = u64::try_from(t).unwrap_or(0) * 1000 / 256;
                let want: Vec<(i32, i32)> = (0..MAX_DORIES)
                    .map(|j| {
                        let (ox, oy, _) = spot(key, j, hull);
                        let (sway, bob) = drift(j, clock);
                        let out = view.to_screen(s.x + ox + sway, s.y + oy + bob);
                        let edge = if ox > 0 {
                            drawn.spot.0 + half
                        } else {
                            drawn.spot.0 - half - super::dory_size(&view)
                        };
                        match phase {
                            DoryPhase::Lowering { ms } => lerp((edge, drawn.waterline), out, ms),
                            DoryPhase::Hauling { ms } => lerp(out, (edge, drawn.waterline), ms),
                            _ => out,
                        }
                    })
                    .collect();
                assert_eq!(got, want, "k{k} slot {n} {phase:?} t{ms}");
            }
        }
    }
}

#[test]
fn a_ship_with_no_open_water_in_reach_shows_no_dory_for_the_whole_trip() {
    // A ship standing in the middle of the island.
    let view = View::new(2);
    let inland = Slot {
        x: 137 << 8,
        y: 84 << 8,
        mirror: false,
        label_above: false,
        row: 0,
    };
    let s = moored(Rig::Sloop, inland, false, 9, DoryPhase::Out);
    assert!(plans(&view, &water(&view), &s).iter().all(Option::is_none));
    assert_eq!(dory_rest_points(&view, &water(&view), &s), Vec::new());
    let drawn = drawn_for(&view, &s);
    for (phase, ms) in trip() {
        let mut one = s.clone();
        one.fx.crew.phases = [phase; MAX_DORIES];
        let mut c = black(&view);
        let t = i32::try_from(ms * 256 / 1000).unwrap_or(0);
        assert_eq!(
            paint_dories(&mut c, &view, &water(&view), &one, &drawn, t),
            Vec::new()
        );
        assert_eq!(c.pixels(), black(&view).pixels());
    }
}

#[test]
fn the_water_counts_covered_pixels_in_any_box_and_all_off_the_picture() {
    // A 4 by 3 picture with two covered pixels, at (1, 0) and (3, 2).
    let mut cover = vec![false; 12];
    cover[1] = true;
    cover[11] = true;
    let water = from_cover(4, 3, &cover);
    assert!(water.covered((1, 0, 1, 0)));
    assert!(water.covered((3, 2, 3, 2)));
    assert!(water.covered((0, 0, 3, 2)));
    assert!(water.covered((-5, -5, 1, 0)));
    assert!(water.covered((2, 1, 9, 9)));
    assert!(!water.covered((0, 0, 0, 2)));
    assert!(!water.covered((2, 0, 3, 1)));
    assert!(!water.covered((0, 1, 2, 2)));
    assert!(water.covered((4, 0, 9, 2)));
    assert!(water.covered((0, 3, 3, 9)));
    assert!(!water.covered((2, 2, 1, 1)));
}

#[test]
fn the_water_of_each_zoom_is_the_picture_of_that_zoom() {
    for k in [1, 2] {
        let view = View::new(k);
        let cover = picture_cover(&view);
        let water = water(&view);
        let lit = cover.iter().filter(|&&b| b).count();
        assert!(lit > 0 && lit < cover.len());
        for (i, &b) in cover.iter().enumerate().step_by(7) {
            let i = i32::try_from(i).unwrap_or(0);
            let (x, y) = (i % view.w, i / view.w);
            // A row no dory reaches is not kept and counts as covered.
            if view.on_sea_row(y) {
                assert_eq!(water.covered((x, y, x, y)), b, "k{k} {x},{y}");
            } else {
                assert!(water.covered((x, y, x, y)) || !b, "k{k} {x},{y}");
            }
        }
    }
}
