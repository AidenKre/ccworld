use super::{Route, SAIL_EDGE_LEFT, SAIL_EDGE_RIGHT, SeaGrid, clear, dist2};
use crate::world::fixed::{Fx, fx, hypot};
use crate::world::geo::{CX, CY, ISLETS, land};
use crate::world::layout::{ANCHORAGE, CALM, FISHING, PIER, Slot};

pub(super) fn all_slots() -> Vec<Slot> {
    PIER.iter()
        .chain(&CALM)
        .chain(&ANCHORAGE)
        .chain(&FISHING)
        .copied()
        .collect()
}

/// Every point every 2 units along the route, by arc length from the start.
fn samples(r: &Route) -> Vec<(Fx, Fx)> {
    let mut out = Vec::new();
    for w in r.points().windows(2) {
        let (a, b) = (w[0], w[1]);
        let n = (hypot(b.0 - a.0, b.1 - a.1) / fx(2)).max(1);
        out.extend((0..=n).map(|i| (a.0 + (b.0 - a.0) * i / n, a.1 + (b.1 - a.1) * i / n)));
    }
    out
}

/// How far along the polyline `p` lies: the first segment it sits on, plus its distance
/// from that segment's start.
fn arc_of(r: &Route, p: (Fx, Fx)) -> Fx {
    let mut walked = 0;
    for w in r.points().windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg = hypot(b.0 - a.0, b.1 - a.1);
        let (da, db) = (hypot(p.0 - a.0, p.1 - a.1), hypot(p.0 - b.0, p.1 - b.1));
        if da + db <= seg + 4 {
            return walked + da;
        }
        walked += seg;
    }
    panic!("({}, {}) is not on the route", p.0, p.1);
}

pub(super) fn check_route(g: &SeaGrid, from: (Fx, Fx), to: (Fx, Fx)) {
    let r = g.route(from, to);
    let name = format!(
        "({}, {}) -> ({}, {})",
        from.0 / 256,
        from.1 / 256,
        to.0 / 256,
        to.1 / 256
    );
    assert!(!r.fallback(), "{name}: fell back");
    assert_eq!(r.points().first(), Some(&from), "{name}");
    assert_eq!(r.points().last(), Some(&to), "{name}");
    for p in samples(&r) {
        let near_end =
            hypot(p.0 - from.0, p.1 - from.1) <= fx(20) || hypot(p.0 - to.0, p.1 - to.1) <= fx(20);
        assert!(
            near_end || g.open(p.0, p.1),
            "{name}: closed at ({}, {})",
            p.0 / 256,
            p.1 / 256
        );
    }
}

#[test]
fn every_slot_reaches_three_others_and_both_edges_over_open_water() {
    let g = SeaGrid::new();
    let slots = all_slots();
    assert_eq!(slots.len(), 31);
    for (i, s) in slots.iter().enumerate() {
        for step in [5, 11, 19] {
            let t = slots[(i + step) % slots.len()];
            check_route(&g, (s.x, s.y), (t.x, t.y));
        }
        check_route(&g, (SAIL_EDGE_LEFT, s.y), (s.x, s.y));
        check_route(&g, (s.x, s.y), (SAIL_EDGE_RIGHT, s.y));
    }
}

#[test]
fn the_sail_edges_are_off_the_picture_on_both_sides() {
    assert_eq!((SAIL_EDGE_LEFT, SAIL_EDGE_RIGHT), (fx(-160), fx(432)));
    let v = crate::world::geo::View::new(2);
    assert!(v.to_screen(SAIL_EDGE_LEFT, CY).0 < 0);
    assert!(v.to_screen(SAIL_EDGE_RIGHT, CY).0 >= v.w);
}

#[test]
fn at_runs_from_the_start_to_the_end_and_clamps_past_it() {
    let g = SeaGrid::new();
    let (from, to) = ((FISHING[11].x, FISHING[11].y), (PIER[1].x, PIER[1].y));
    let r = g.route(from, to);
    let start = r.at(0);
    assert_eq!((start.x, start.y), from);
    for p in [1000, 1001, 1500, u32::MAX] {
        let end = r.at(p);
        assert_eq!((end.x, end.y), to, "{p}");
    }
    let mid = r.at(500);
    let half = arc_of(&r, (mid.x, mid.y));
    assert!((half - fx(r.len_units()) / 2).abs() <= fx(1), "{half}");
}

#[test]
fn positions_move_forward_along_the_route() {
    let g = SeaGrid::new();
    for (a, b) in [
        (FISHING[8], PIER[3]),
        (PIER[0], ANCHORAGE[1]),
        (FISHING[2], FISHING[3]),
    ] {
        let r = g.route((a.x, a.y), (b.x, b.y));
        assert!(r.points().len() > 2, "a corner to cross");
        let mut last = 0;
        for p in (0..=1000).step_by(10) {
            let at = r.at(p);
            let arc = arc_of(&r, (at.x, at.y));
            assert!(arc >= last, "{p}: {arc} < {last}");
            last = arc;
        }
        assert!(last + fx(1) >= fx(r.len_units()));
    }
}

#[test]
fn heading_follows_the_sign_of_the_segment_dx() {
    let pts = vec![
        (0, 0),
        (fx(10), 0),
        (fx(10), fx(10)),
        (0, fx(10)),
        (0, fx(20)),
    ];
    let r = Route::new(pts, false);
    assert_eq!(r.len_units(), 40);
    assert!(!r.at(100).heading_left, "east");
    assert!(!r.at(375).heading_left, "south after east keeps east");
    assert!(r.at(625).heading_left, "west");
    assert!(r.at(875).heading_left, "south after west keeps west");
    let at = r.at(375);
    assert_eq!((at.x, at.y), (fx(10), fx(5)));
}

#[test]
fn a_route_that_starts_west_or_straight_down_heads_that_way() {
    let r = Route::new(vec![(fx(10), 0), (0, 0)], false);
    assert!(r.at(0).heading_left);
    assert!(r.at(1000).heading_left);
    let down = Route::new(vec![(0, 0), (0, fx(10))], false);
    assert!(!down.at(500).heading_left);
}

#[test]
fn a_route_to_its_own_start_stays_put() {
    let g = SeaGrid::new();
    let p = (FISHING[5].x, FISHING[5].y);
    let r = g.route(p, p);
    assert!(!r.fallback());
    assert_eq!(r.len_units(), 0);
    let at = r.at(700);
    assert_eq!((at.x, at.y), p);
}

#[test]
fn a_route_is_never_shorter_than_the_straight_line() {
    let g = SeaGrid::new();
    let slots = all_slots();
    for (i, s) in slots.iter().enumerate() {
        let t = slots[(i + 7) % slots.len()];
        let r = g.route((s.x, s.y), (t.x, t.y));
        let straight = hypot(t.x - s.x, t.y - s.y);
        assert!(fx(r.len_units()) + fx(1) >= straight, "{i}");
    }
}

fn nearest(slots: &[Slot], p: (Fx, Fx)) -> Slot {
    *slots
        .iter()
        .min_by_key(|s| hypot(s.x - p.0, s.y - p.1))
        .unwrap()
}

/// Whether some corner of `r` has land between it and its foot on the straight line from
/// `a` to `b`: the route bends round land.
fn bends_round_land(r: &Route, a: (Fx, Fx), b: (Fx, Fx)) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy);
    r.points().iter().any(|&(px, py)| {
        let t = i64::from(px - a.0) * i64::from(dx) + i64::from(py - a.1) * i64::from(dy);
        let foot = |v: Fx, d: Fx| v + Fx::try_from(i64::from(d) * t / len2).unwrap();
        let (qx, qy) = (foot(a.0, dx), foot(a.1, dy));
        (0..=32).any(|i| land(px + (qx - px) * i / 32, py + (qy - py) * i / 32).is_some())
    })
}

fn crosses_land(a: (Fx, Fx), b: (Fx, Fx)) -> bool {
    (0..=256).any(|i| land(a.0 + (b.0 - a.0) * i / 256, a.1 + (b.1 - a.1) * i / 256).is_some())
}

#[test]
fn the_east_fishing_grounds_reach_the_middle_berth_within_the_length_bound() {
    let g = SeaGrid::new();
    let a = nearest(&FISHING, (CX + fx(200), CY));
    let b = nearest(&CALM, (CX, CY + fx(40)));
    assert_eq!(
        ((a.x, a.y), (b.x, b.y)),
        ((fx(358), fx(65)), (fx(118), fx(125) + 64))
    );
    let r = g.route((a.x, a.y), (b.x, b.y));
    let straight = hypot(b.x - a.x, b.y - a.y);
    assert!(
        fx(r.len_units()) < 2 * straight + fx(120),
        "{}",
        r.len_units()
    );
    // The straight line runs over a skerry and the east pier, so the route bends.
    assert!(fx(r.len_units()) > straight);
}

#[test]
fn the_east_fishing_grounds_reach_the_west_wharf_round_the_island() {
    let g = SeaGrid::new();
    let (a, b) = ((FISHING[3].x, FISHING[3].y), (PIER[0].x, PIER[0].y));
    assert!(crosses_land(a, b), "the island lies between them");
    let r = g.route(a, b);
    let straight = hypot(b.0 - a.0, b.1 - a.1);
    assert!(
        fx(r.len_units()) < 2 * straight + fx(120),
        "{}",
        r.len_units()
    );
    assert!(bends_round_land(&r, a, b), "{:?}", r.points());
    for w in r.points().windows(2) {
        assert!(!crosses_land(w[0], w[1]), "{:?}", r.points());
    }
}

#[test]
fn the_same_request_gives_the_same_route_and_grid() {
    let (g1, g2) = (SeaGrid::new(), SeaGrid::new());
    assert_eq!(g1, g2);
    let (a, b) = ((FISHING[6].x, FISHING[6].y), (PIER[3].x, PIER[3].y));
    assert_eq!(g1.route(a, b), g2.route(a, b));
}

#[test]
fn a_star_expands_each_cell_at_most_once() {
    let g = SeaGrid::new();
    let slots = all_slots();
    for (i, s) in slots.iter().enumerate() {
        let t = slots[(i + 11) % slots.len()];
        let mut seen = vec![0u8; g.open.len()];
        let r = g.route_with((s.x, s.y), (t.x, t.y), &mut |c| seen[c] += 1);
        assert!(!r.fallback());
        assert!(seen.iter().all(|&n| n <= 1), "{i}");
        assert!(seen.contains(&1), "{i}");
    }
}

#[test]
fn no_open_water_falls_back_to_a_straight_line() {
    let mut g = SeaGrid::new();
    g.open.iter_mut().for_each(|o| *o = false);
    let (a, b) = ((fx(-100), fx(50)), (fx(300), fx(50)));
    let r = g.route(a, b);
    assert!(r.fallback());
    assert_eq!(r.points(), &[a, b]);
    assert_eq!(r.len_units(), 400);
}

fn checksum(g: &SeaGrid) -> u64 {
    g.open.iter().fold(0xcbf2_9ce4_8422_2325, |h, &o| {
        (h ^ u64::from(o)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn the_grid_spans_the_sea_rows_beyond_both_edges() {
    let g = SeaGrid::new();
    let v = crate::world::geo::View::new(1);
    assert_eq!(g.y0, v.to_world(0, v.hz + 2).1);
    assert_eq!((g.cols, g.rows), (153, 57));
    assert_eq!(g.open.len(), 153 * 57);
    assert_eq!(g.centre(0), (fx(-168), g.y0));
    assert_eq!(g.centre(153 * 57 - 1), (fx(440), g.y0 + fx(4 * 56)));
    assert!(g.y0 + fx(4 * 56) <= v.to_world(0, v.bottom - 2).1);
    assert!(g.y0 + fx(4 * 57) > v.to_world(0, v.bottom - 2).1);
}

#[test]
fn the_open_cells_are_pinned_beside_three_targeted_cells() {
    let g = SeaGrid::new();
    assert_eq!(g.open.iter().filter(|&&o| o).count(), 7639);
    assert_eq!(checksum(&g), 13_138_710_042_356_483_406);
    assert!(g.open(fx(-100), 0), "open sea");
    assert!(!g.open(CX, CY), "the island");
    assert!(
        land(fx(40), fx(77)).is_none() && !g.open(fx(40), fx(77)),
        "on the west wharf"
    );
    assert!(g.open(fx(20), fx(95)), "just south of it");
}

#[test]
fn open_is_false_off_the_grid_and_takes_the_nearest_cell() {
    let g = SeaGrid::new();
    let y = g.y0 + fx(4 * 8);
    assert!(g.open(fx(-168), y) && g.open(fx(-170), y));
    assert!(!g.open(fx(-170) - 1, y));
    assert!(g.open(fx(442) - 1, y) && !g.open(fx(442), y));
    assert!(g.open(fx(0), g.y0 - fx(2)) && !g.open(fx(0), g.y0 - fx(2) - 1));
    let last = g.y0 + fx(4 * 56);
    assert!(g.open(fx(0), last + fx(2) - 1) && !g.open(fx(0), last + fx(2)));
}

#[test]
fn a_ship_keeps_four_units_from_a_wharf() {
    // The west wharf runs from x 34 to 82 at y 77.
    assert!(clear(&mut near_isles(), fx(34), fx(73)));
    assert!(!clear(&mut near_isles(), fx(34), fx(73) + 1));
    assert!(clear(&mut near_isles(), fx(34), fx(81)));
    assert!(!clear(&mut near_isles(), fx(34), fx(81) - 1));
    assert!(clear(&mut near_isles(), fx(30), fx(81)) && clear(&mut near_isles(), fx(38), fx(81)));
}

#[test]
fn a_ship_keeps_ten_units_from_the_middle_of_a_skerry() {
    // The skerry at (400, 40), 8 wide: a 6-unit disc round (404, 40), plus the clearance.
    assert!(clear(&mut near_isles(), fx(404), fx(50)));
    assert!(!clear(&mut near_isles(), fx(404), fx(50) - 1));
    assert!(clear(&mut near_isles(), fx(394), fx(40)));
    assert!(!clear(&mut near_isles(), fx(394) + 1, fx(40)));
}

#[test]
fn a_ship_keeps_its_hull_and_keel_off_land() {
    // Walk west along a row from open sea to the first land (the east islet): the hull reaches
    // 16 units ahead.
    let y = ISLETS[0].cy;
    let coast = (0..200)
        .map(|i| fx(420 - i))
        .find(|&x| land(x, y).is_some())
        .unwrap();
    assert!(!clear(&mut near_isles(), coast + fx(16), y));
    assert!(clear(&mut near_isles(), coast + fx(17), y));
    // And down to the northernmost point of the island's coast, where the land along the
    // hull is no nearer: the keel reaches 4 units below the waterline.
    let shore = |x: i32| (-20..120).find(|&y| land(fx(x), fx(y)).is_some()).unwrap();
    let top = (80..=190).min_by_key(|&x| (shore(x), x)).unwrap();
    let y = fx(shore(top));
    assert!(!clear(&mut near_isles(), fx(top), y - fx(4)));
    assert!(clear(&mut near_isles(), fx(top), y - fx(5)));
}

#[test]
fn dist2_measures_to_the_nearest_point_of_the_segment() {
    let (a, b) = ((0, 0), (fx(10), 0));
    assert_eq!(dist2((fx(5), fx(3)), a, b), i64::from(fx(3)).pow(2));
    assert_eq!(dist2((fx(-3), fx(4)), a, b), i64::from(fx(5)).pow(2));
    assert_eq!(dist2((fx(13), fx(4)), a, b), i64::from(fx(5)).pow(2));
    assert_eq!(dist2((fx(3), fx(4)), a, a), i64::from(fx(5)).pow(2));
    let diag = dist2((0, fx(10)), (0, 0), (fx(10), fx(10)));
    assert_eq!(diag, i64::from(fx(50)) * 256);
}

#[test]
fn steps_cost_ten_straight_and_fourteen_diagonal_and_never_cut_a_corner() {
    let mut g = SeaGrid::new();
    g.open.iter_mut().for_each(|o| *o = true);
    let mid = g.index(10, 10);
    let mut all: Vec<(usize, u32)> = g.neighbours(mid).collect();
    all.sort_unstable();
    let at = |c: i32, r: i32| usize::try_from(r * 153 + c).unwrap();
    let want = vec![
        (at(9, 9), 14),
        (at(10, 9), 10),
        (at(11, 9), 14),
        (at(9, 10), 10),
        (at(11, 10), 10),
        (at(9, 11), 14),
        (at(10, 11), 10),
        (at(11, 11), 14),
    ];
    assert_eq!(all, want);
    g.open[at(11, 10)] = false;
    let some: Vec<usize> = g.neighbours(mid).map(|(j, _)| j).collect();
    assert_eq!(some.len(), 5, "east and its two diagonals are gone");
    assert!(!some.contains(&at(11, 9)) && !some.contains(&at(11, 11)));
    assert_eq!(g.neighbours(g.index(0, 0)).count(), 3, "a corner cell");
    assert_eq!(g.neighbours(g.index(152, 56)).count(), 3, "the far corner");
}

#[test]
fn the_estimate_is_the_octile_distance() {
    let g = SeaGrid::new();
    assert_eq!(g.estimate(g.index(3, 4), g.index(10, 6)), 10 * 7 + 4 * 2);
    assert_eq!(g.estimate(g.index(10, 6), g.index(3, 4)), 78);
    assert_eq!(g.estimate(g.index(3, 4), g.index(4, 14)), 10 * 10 + 4);
}

#[test]
fn a_closed_endpoint_joins_the_nearest_open_cell() {
    let g = SeaGrid::new();
    let near = g.nearest_open((CX, CY)).unwrap();
    assert!(g.open[near]);
    let (nx, ny) = g.centre(near);
    // No open cell is nearer in steps: every cell within one step less is closed.
    let steps = (nx - CX).abs().max((ny - CY).abs()) / fx(4);
    assert!(steps > 0, "the middle of the island is closed");
    let (c0, r0) = g.nearest_cell(CX, CY);
    for r in r0 - steps + 1..r0 + steps {
        for c in c0 - steps + 1..c0 + steps {
            assert!(!g.open[g.index(c, r)], "({c}, {r})");
        }
    }
    assert_eq!(
        g.nearest_open((fx(-100), 0)),
        Some(g.index(g.nearest_cell(fx(-100), 0).0, g.nearest_cell(fx(-100), 0).1))
    );
    assert_eq!(g.nearest_open((fx(-900), fx(-900))), Some(0));
    // Points off the grid start from the edge cell they are clamped to.
    let (far_right, last) = (g.index(152, 10), g.index(152, 56));
    assert!(g.open[far_right] && g.open[last]);
    assert_eq!(
        g.nearest_open((fx(900), g.centre(far_right).1)),
        Some(far_right)
    );
    assert_eq!(g.nearest_open((fx(900), fx(900))), Some(last));
    assert_eq!(g.nearest_open((fx(0), fx(900))), Some(g.index(42, 56)));
}

#[test]
fn string_pulling_drops_corners_on_a_clear_straight_run() {
    let g = SeaGrid::new();
    let pts: Vec<(Fx, Fx)> = (0..10).map(|i| (fx(-140 + 4 * i), fx(2))).collect();
    assert_eq!(g.pull(&pts), vec![pts[0], pts[9]]);
    let round = vec![(fx(-90), fx(60)), (fx(-60), fx(40)), (fx(-30), fx(60))];
    assert_eq!(
        g.pull(&round).len(),
        3,
        "the skerry at (-60, 60) is in the way"
    );
    assert!(!g.clear_line((fx(-80), fx(60)), (fx(-40), fx(60))));
    assert!(g.clear_line((fx(-80), fx(40)), (fx(-40), fx(40))));
}

#[test]
fn the_default_grid_is_the_new_grid() {
    assert_eq!(SeaGrid::default(), SeaGrid::new());
}

#[test]
fn routes_round_the_island_are_pinned() {
    // Pinned so a change to the search, its costs or the string pulling shows up here; a
    // new pin needs the gallery's `sea-routes` looked at again.
    let g = SeaGrid::new();
    let (a, b) = (FISHING[3], PIER[0]);
    let west = g.route((a.x, a.y), (b.x, b.y));
    let corners = [
        (78848, 40960),
        (62464, 19036),
        (61440, 18012),
        (39936, 13916),
        (16384, 13916),
        (12288, 18012),
        (13568, 18752),
    ];
    assert_eq!(west.points(), &corners);
    assert_eq!(west.len_units(), 318);
    // The mole closes the inner harbour to the west, so the way in is round its east end.
    let (a, b) = (ANCHORAGE[8], CALM[1]);
    let east = g.route((a.x, a.y), (b.x, b.y));
    assert_eq!(east.points().len(), 4);
    assert_eq!(east.len_units(), 318);
    assert_eq!(east.points()[1], (63488, 35420));
}

/// The islands a view shows to a ship near the home island: the checks here lie there.
fn near_isles() -> crate::world::geo::isles::Lookup {
    use crate::world::geo::isles::{Lookup, Shown};
    Lookup::new(Shown::ALL)
}
