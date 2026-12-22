//! Tests for `geo`.

use super::*;

/// Land and crag pixels over the whole picture.
fn count(view: &View) -> (usize, usize) {
    let m = LandMask::new(view);
    let mut lands = 0;
    let mut crags = 0;
    for y in 0..view.h {
        for x in 0..view.w {
            lands += usize::from(m.is_land(x, y));
            crags += usize::from(m.is_crag(x, y));
        }
    }
    (lands, crags)
}

#[test]
fn constants_equal_the_art_times_256() {
    assert_eq!((CX, CY), (136 * 256, 86 * 256));
    assert_eq!(
        BODY,
        Ellipse {
            cx: fx(137),
            cy: fx(84),
            rx: fx(60),
            ry: fx(23)
        }
    );
    assert_eq!(
        ISLETS[3],
        Ellipse {
            cx: fx(-96),
            cy: fx(194),
            rx: fx(20),
            ry: fx(7)
        }
    );
    assert_eq!((LIGHT, CHURCH), ((fx(138), fx(76)), (fx(171), fx(89))));
    assert_eq!(
        (SKERRIES[0], SKERRIES[13]),
        ((fx(262), fx(128), fx(8)), (fx(-10), fx(64), fx(8)))
    );
    assert_eq!(
        (ICE[0], ICE[17]),
        ((fx(226), fx(134), fx(10)), (fx(30), fx(10), fx(7)))
    );
    assert_eq!(PINES.len(), 46);
    assert_eq!((PINES[0], PINES[45]), ((fx(98), fx(72)), (fx(-56), fx(97))));
    assert_eq!((LAMPS[0], LAMPS[8]), ((fx(36), fx(75)), (fx(132), fx(98))));
    assert_eq!(PATHS.map(<[_]>::len), [7, 4, 4, 2]);
    assert_eq!(PATHS[0][6], (fx(87), fx(88)));
    assert_eq!(
        HOUSES[0],
        House {
            x: fx(96),
            y: fx(80),
            w: fx(7),
            wall: WHITE
        }
    );
    assert_eq!(
        HOUSES[18],
        House {
            x: fx(374),
            y: fx(195),
            w: fx(7),
            wall: OCHRE
        }
    );
    assert_eq!(
        RED,
        Rgb {
            r: 132,
            g: 46,
            b: 42
        }
    );
    assert_eq!(
        SHADOW,
        Rgb {
            r: 120,
            g: 140,
            b: 178
        }
    );
}

#[test]
fn inside_is_strict_and_grows() {
    let e = Ellipse {
        cx: fx(10),
        cy: fx(20),
        rx: fx(4),
        ry: fx(2),
    };
    assert!(inside(fx(10), fx(20), &e, 0, 0));
    assert!(inside(fx(13), fx(20), &e, 0, 0));
    assert!(!inside(fx(14), fx(20), &e, 0, 0));
    assert!(!inside(fx(10), fx(22), &e, 0, 0));
    assert!(inside(fx(10), fx(21), &e, 0, 0));
    assert!(inside(fx(14), fx(20), &e, 0, fx(1)));
    assert!(!inside(fx(10), fx(21), &e, 200, 0));
}

#[test]
fn inside_adds_the_wobble_term_to_the_sum() {
    let e = Ellipse {
        cx: fx(0),
        cy: fx(0),
        rx: fx(10),
        ry: fx(10),
    };
    // At x = 5 the squared distance is 0.25, so a wobble of 0.7 leaves 0.95 < 1 but 0.8 does not.
    assert!(inside(fx(5), 0, &e, 179, 0));
    assert!(!inside(fx(5), 0, &e, 205, 0));
}

#[test]
fn wobble_is_pinned() {
    let got = [
        wobble(0, 0),
        wobble(fx(136), fx(86)),
        wobble(fx(-200), fx(0)),
        wobble(fx(300), fx(150)),
    ];
    assert_eq!(got, [28, 4, -35, -13]);
}

#[test]
fn wobble_stays_within_its_weights() {
    for x in (-300..400).step_by(13) {
        for y in (-50..250).step_by(11) {
            let w = wobble(fx(x), fx(y));
            assert!(w.abs() <= W1 + W2 + W3, "{x},{y}: {w}");
        }
    }
}

#[test]
fn land_finds_each_landmass_and_the_sea() {
    assert_eq!(land(LIGHT.0, LIGHT.1), Some(0));
    assert!(crag(LIGHT.0, LIGHT.1));
    for (i, e) in ISLETS.iter().enumerate() {
        assert_eq!(
            land(e.cx, e.cy),
            Some(u8::try_from(i + 1).unwrap_or(0)),
            "islet {i}"
        );
    }
    assert_eq!(land(BAY.cx, BAY.cy), None);
    assert_eq!(land(fx(-200), 0), None);
    assert_eq!(land(EAST_POINT.cx, EAST_POINT.cy), Some(0));
}

#[test]
fn a_point_more_than_a_quarter_of_a_radius_past_an_ellipses_box_is_not_near_it() {
    let e = Ellipse {
        cx: fx(10),
        cy: fx(20),
        rx: fx(40),
        ry: fx(8),
    };
    // The reach is 50 units across and 10 down from the centre.
    for (dx, dy, want) in [
        (50, 10, true),
        (-50, -10, true),
        (51, 0, false),
        (-51, 0, false),
        (0, 11, false),
        (0, -11, false),
    ] {
        assert_eq!(near(e.cx + fx(dx), e.cy + fx(dy), &e), want, "{dx}, {dy}");
    }
}

#[test]
fn land_is_what_the_ellipses_say_near_the_coasts_and_far_out_at_sea() {
    let rule = |x, y| {
        let w = wobble(x, y);
        if inside(x, y, &BAY, 0, 0) {
            None
        } else if inside(x, y, &BODY, w, 0) || inside(x, y, &EAST_POINT, w, 0) {
            Some(0)
        } else {
            (1u8..)
                .zip(&ISLETS)
                .find(|(_, e)| inside(x, y, e, w, 0))
                .map(|(i, _)| i)
        }
    };
    for y in -60..260 {
        for x in -300..560 {
            let (x, y) = (fx(x), fx(y));
            assert_eq!(land(x, y), rule(x, y), "at {x}, {y}");
        }
    }
}

#[test]
fn crag_is_a_small_part_of_the_island() {
    assert!(crag(CRAG.cx, CRAG.cy));
    assert!(crag(CRAG.cx + CRAG.rx - fx(8), CRAG.cy));
    assert!(!crag(fx(60), fx(100)));
    assert!(!crag(CX, fx(110)));
}

#[test]
fn view_sizes_follow_k() {
    let one = View::new(1);
    assert_eq!(
        (one.k, one.s, one.w, one.h, one.hz, one.bottom),
        (1, 133, 272, 160, 26, 148)
    );
    let two = View::new(2);
    assert_eq!(
        (two.k, two.s, two.w, two.h, two.hz, two.bottom),
        (2, 266, 544, 320, 52, 296)
    );
    assert_eq!(View::new(0), one);
    assert_eq!(View::new(-5), one);
    assert_eq!(View::new(3), two);
}

#[test]
fn the_smallest_window_has_the_view_of_k_one() {
    assert_eq!(View::sized(136, 40), View::new(1));
}

#[test]
fn a_window_is_all_picture_with_the_island_where_it_was() {
    let v = View::sized(204, 60);
    assert_eq!(
        (v.k, v.s, v.w, v.h, v.hz, v.bottom),
        (1, 133, 408, 240, 26, 228)
    );
    // 26 + (228 - 26) * 60 / 122 = 125, the row the island's anchor keeps its share of the sea at.
    assert_eq!(v.anchor_y, 125);
    assert_eq!(v.to_screen(CX, CY), (204, 125));
    assert_eq!(View::sized(137, 41).to_screen(CX, CY), (137, 87));
    assert_eq!(View::sized(137, 41).bottom, 152);
    assert_eq!(v.label_cell(), (2, 4));
}

#[test]
fn to_world_inverts_to_screen_in_a_window() {
    let v = View::sized(204, 60);
    assert_eq!(v.to_world(204, 125), (CX, CY));
    let (x, y) = v.to_screen(fx(120), fx(40));
    let (bx, by) = v.to_world(x, y);
    assert!((bx - fx(120)).abs() <= 2 * ONE);
    assert!((by - fx(40)).abs() <= 2 * ONE);
}

#[test]
fn centre_maps_to_screen_middle() {
    assert_eq!(View::new(1).to_screen(CX, CY), (136, 86));
    assert_eq!(View::new(2).to_screen(CX, CY), (272, 172));
}

#[test]
fn to_screen_scales_distance_from_the_centre() {
    // 0.52 pixels per world unit at k = 1, so 100 units east and 50 south is (52, 26).
    assert_eq!(
        View::new(1).to_screen(CX + fx(100), CY + fx(50)),
        (188, 112)
    );
    assert_eq!(
        View::new(2).to_screen(CX - fx(100), CY - fx(50)),
        (168, 120)
    );
}

#[test]
fn to_world_inverts_to_screen_within_a_pixel() {
    let points = [
        (fx(0), fx(0)),
        (LIGHT.0, LIGHT.1),
        (fx(322), fx(80)),
        (fx(-44), fx(150)),
        (fx(200), fx(30)),
    ];
    for k in [1, 2] {
        let v = View::new(k);
        for (wx, wy) in points {
            let (sx, sy) = v.to_screen(wx, wy);
            let (bx, by) = v.to_world(sx, sy);
            let pixel = 2 * ONE / k;
            assert!((bx - wx).abs() <= pixel, "k={k} x {wx} -> {bx}");
            assert!((by - wy).abs() <= pixel, "k={k} y {wy} -> {by}");
        }
    }
    let v = View::new(1);
    assert_eq!(v.to_world(136, 86), (CX, CY));
}

#[test]
fn len_scales_and_floors() {
    let v = View::new(1);
    assert_eq!(v.len(fx(10), 3), 5);
    assert_eq!(v.len(fx(1), 3), 3);
    assert_eq!(v.len(fx(100), 0), 52);
    assert_eq!(View::new(2).len(fx(10), 3), 10);
}

#[test]
fn sea_rows_exclude_two_rows_at_each_edge() {
    let v = View::new(1);
    assert!(!v.on_sea_row(v.hz + 1));
    assert!(v.on_sea_row(v.hz + 2));
    assert!(v.on_sea_row(v.bottom - 3));
    assert!(!v.on_sea_row(v.bottom - 2));
}

#[test]
fn label_cell_is_two_by_four_pixels_per_k() {
    assert_eq!(View::new(1).label_cell(), (2, 4));
    assert_eq!(View::new(2).label_cell(), (4, 8));
}

#[test]
fn land_pixel_counts_are_pinned() {
    assert_eq!(count(&View::new(1)), (1758, 166));
    assert_eq!(count(&View::new(2)), (7058, 670));
}

#[test]
fn mask_answers_for_targeted_pixels() {
    for k in [1, 2] {
        let v = View::new(k);
        let m = LandMask::new(&v);
        let (lx, ly) = v.to_screen(LIGHT.0, LIGHT.1);
        assert!(m.is_land(lx, ly));
        assert!(m.is_crag(lx, ly));
        assert_eq!(m.landmass(lx, ly), Some(0));
        let (bx, by) = v.to_screen(BAY.cx, BAY.cy);
        assert!(!m.is_land(bx, by));
        assert_eq!(m.landmass(bx, by), None);
        assert!(!m.is_crag(bx, by));
        let (ix, iy) = v.to_screen(ISLETS[2].cx, ISLETS[2].cy);
        assert_eq!(m.landmass(ix, iy), Some(3));
        assert!(!m.is_crag(ix, iy));
    }
}

#[test]
fn mask_is_empty_outside_its_rows_and_columns() {
    let v = View::new(1);
    let m = LandMask::new(&v);
    let (lx, ly) = v.to_screen(LIGHT.0, LIGHT.1);
    assert!(!m.is_land(-1, ly));
    assert!(!m.is_crag(-1, ly));
    assert!(!m.is_land(v.w, ly));
    assert!(!m.is_land(lx, v.hz));
    assert!(!m.is_land(lx, v.bottom + 1));
    assert!(!m.is_crag(lx, v.hz));
    assert_eq!(m.landmass(-1, ly), None);
}

#[test]
fn mask_edges_follow_the_first_and_last_row() {
    let v = View::new(1);
    let m = LandMask::new(&v);
    let rows_with_land: Vec<i32> = (0..v.h)
        .filter(|&y| (0..v.w).any(|x| m.is_land(x, y)))
        .collect();
    assert!(rows_with_land.first().is_some_and(|&y| y > v.hz));
    assert!(rows_with_land.last().is_some_and(|&y| y <= v.bottom));
}

/// Pixels of the home island at k = 1 and k = 2 in the larger island ADR 0039 replaced.
const OLD_HOME: [(i32, usize); 2] = [(1, 1987), (2, 7966)];

#[test]
fn the_home_island_is_well_under_its_old_size() {
    for (k, old) in OLD_HOME {
        let v = View::new(k);
        let m = LandMask::new(&v);
        let home = (0..v.h)
            .flat_map(|y| (0..v.w).map(move |x| (x, y)))
            .filter(|&(x, y)| m.landmass(x, y) == Some(0))
            .count();
        assert!(home * 10 <= old * 7, "k={k}: {home} of the old {old}");
    }
}

#[test]
fn everything_that_stands_on_land_is_on_land() {
    let houses = HOUSES.iter().map(|h| (h.x, h.y));
    let wet: Vec<(Fx, Fx)> = PINES
        .iter()
        .copied()
        .chain(houses)
        .chain([LIGHT, CHURCH])
        .filter(|&(x, y)| land(x, y).is_none())
        .map(|(x, y)| (x / 256, y / 256))
        .collect();
    assert_eq!(wet, []);
}

#[test]
fn a_shaft_reaches_two_fifths_of_the_width_up_to_the_longest_reach() {
    let reach = |cols| View::sized(cols, 40).beam_reach();
    assert_eq!((reach(136), reach(272)), (108, 217));
    assert_eq!((reach(539), reach(540)), (431, BEAM_REACH_MAX));
    assert_eq!((reach(680), reach(1000)), (BEAM_REACH_MAX, BEAM_REACH_MAX));
    assert_eq!(View::new(2).beam_reach(), 217);
}

#[test]
fn the_mask_answers_as_the_world_does_at_every_pixel_of_several_windows() {
    for view in [
        View::new(1),
        View::new(2),
        View::sized(136, 40),
        View::sized(204, 60),
        View::sized(300, 90),
        View::sized(408, 120),
    ] {
        let m = LandMask::new(&view);
        let (mut lands, mut crags) = (0, 0);
        for y in -2..view.h + 2 {
            for x in -2..view.w + 2 {
                let (wx, wy) = view.to_world(x, y);
                let held = x >= 0 && x < view.w && y > view.hz && y <= view.bottom;
                let who = land_in(&view, wx, wy).filter(|_| held);
                let crag = match who {
                    Some(0) => crag(wx, wy),
                    Some(ISLE) => on_ridge(&view, wx, wy),
                    _ => false,
                };
                assert_eq!(m.landmass(x, y), who, "{x},{y}");
                assert_eq!(m.is_crag(x, y), crag, "{x},{y}");
                lands += usize::from(who.is_some());
                crags += usize::from(crag);
            }
        }
        assert!(lands > 1000 && crags > 100, "{lands} {crags}");
    }
}

/// Whether the point is on the rock of the big island of `view` it stands on.
fn on_ridge(view: &View, wx: Fx, wy: Fx) -> bool {
    let mut lookup = isles::Lookup::new(isles::Shown::of(view));
    let ridge = lookup.at(wx, wy).and_then(isles::Isle::ridge);
    ridge.is_some_and(|e| inside(wx, wy, &e, mul(CRAG_WOBBLE, wobble(wx, wy)), 0))
}

/// The runs of one landmass and one crag along every row of `view`'s sea, counted from the
/// land the view shows: the runs of the home island and the islets, and those of the islands.
fn land_runs(view: &View) -> (usize, usize) {
    let (mut fixed, mut isle) = (0, 0);
    for y in view.hz + 1..=view.bottom {
        let mut last = None;
        for x in 0..view.w {
            let (wx, wy) = view.to_world(x, y);
            let now = land_in(view, wx, wy).map(|who| {
                let rock = match who {
                    0 => crag(wx, wy),
                    ISLE => on_ridge(view, wx, wy),
                    _ => false,
                };
                (who, rock)
            });
            match now {
                Some((ISLE, _)) if now != last => isle += 1,
                Some(_) if now != last => fixed += 1,
                _ => {}
            }
            last = now;
        }
    }
    (fixed, isle)
}

#[test]
fn the_mask_keeps_only_the_land_so_it_does_not_grow_with_the_window() {
    let (small_view, big_view) = (View::sized(136, 40), View::sized(408, 120));
    let (small, big) = (LandMask::new(&small_view), LandMask::new(&big_view));
    let (fixed, isle) = land_runs(&big_view);
    assert_eq!(small.stretches.len(), land_runs(&small_view).0);
    assert_eq!(big.stretches.len(), fixed + isle);
    // The home island and the islets take what they take in the smallest window.
    assert_eq!(fixed, small.stretches.len());
    // Each island shown takes at most three runs (rock between two of snow) a row of its box.
    let (lo, hi) = (
        big_view.to_world(0, big_view.hz),
        big_view.to_world(big_view.w, big_view.bottom),
    );
    let most: i32 = isles::around(isles::Shown::of(&big_view), lo, hi)
        .map(|i| 3 * (big_view.len(2 * i.reach.ry, 1) + 1))
        .sum();
    assert!(
        isle > 0 && isle <= usize::try_from(most).unwrap_or(0),
        "{isle} of {most}"
    );
    assert!(small.stretches.len() < 1000);
}

#[test]
fn a_hull_is_clear_of_the_islets_only_past_the_furthest_their_coasts_wobble() {
    let (e, half, gap) = (ISLETS[0], fx(17), fx(20));
    // 1.144 of each radius.
    let (rx, ry) = (6446, 2637);
    let (west, east) = (e.cx - rx - half - gap, e.cx + rx + half + gap);
    for (x, y, nearer) in [
        (e.cx, e.cy - ry - gap, (0, 8)),
        (e.cx, e.cy + ry + gap, (0, -8)),
        (west, e.cy, (8, 0)),
        (east, e.cy, (-8, 0)),
    ] {
        assert!(clear_of_islets(x, y, half, gap), "({x}, {y})");
        assert!(
            !clear_of_islets(x + nearer.0, y + nearer.1, half, gap),
            "({x}, {y}) moved {nearer:?}"
        );
    }
    // Off a corner of the box round the coast, the curve lies further off than the box does.
    let (x, y) = (e.cx + rx + half, e.cy - ry);
    assert!(clear_of_islets(x, y, half, fx(6)));
    assert!(!clear_of_islets(x, y, half, fx(9)));
}

#[test]
fn a_hull_on_an_islet_is_never_clear_however_little_water_is_asked() {
    for e in ISLETS {
        assert!(!clear_of_islets(e.cx, e.cy, fx(1), 1));
        assert!(!clear_of_islets(e.cx + e.rx, e.cy, fx(1), 1));
    }
    assert!(clear_of_islets(CX, CY, fx(17), fx(20)), "no islet there");
}
