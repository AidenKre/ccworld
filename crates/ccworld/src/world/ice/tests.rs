use ccworld_term::Rgb;

mod edge;

use edge::{is_iced, within};

use super::WORKED_OUT;

use super::super::canvas::Canvas;
use super::super::fixed::{Fx, fx};
use super::super::geo::{CX, CY, LandMask, View};
use super::super::layout::{ANCHORAGE, FISHING, PIER};
use super::{
    BAND, CRACK, FILL, Field, ICE_FULL, RIM, Shape, Sure, ice_layer, thaw_layer, zones_with,
};

/// Every sea pixel of `view`: rows below the horizon down to the last sea row, not land.
fn sea_pixels(view: &View, mask: &LandMask) -> Vec<(i32, i32)> {
    let mut all = Vec::new();
    for y in view.hz + 1..=view.bottom {
        for x in 0..view.w {
            if !mask.is_land(x, y) {
                all.push((x, y));
            }
        }
    }
    all
}

/// Whether the centre of screen pixel `(x, y)` is iced at `share`.
fn iced_px(view: &View, share: u16, (x, y): (i32, i32)) -> bool {
    let (wx, wy) = view.to_world(x, y);
    is_iced(view, share, wx, wy)
}

/// The layer's pixel at `(x, y)`.
fn at(layer: &[Option<Rgb>], view: &View, x: i32, y: i32) -> Option<Rgb> {
    let i = usize::try_from(y * view.w + x).unwrap_or(usize::MAX);
    layer.get(i).copied().flatten()
}

/// The layer pasted on a black canvas.
fn pasted(view: &View, layer: &[Option<Rgb>]) -> Canvas {
    let mut c = Canvas::new(view.w, view.h);
    c.paste(layer, view.w, (0, 0));
    c
}

#[test]
fn no_share_is_no_ice_anywhere() {
    let view = View::new(1);
    let mask = LandMask::new(&view);
    let layer = ice_layer(&view, &mask, 0);
    assert_eq!(layer.len(), usize::try_from(view.w * view.h).unwrap_or(0));
    assert!(layer.iter().all(Option::is_none));
    assert!(
        !is_iced(&view, 0, fx(-120), fx(100)),
        "not even at the edge"
    );
}

/// Views of several window sizes at both zooms.
fn views() -> Vec<View> {
    let sized = [
        (80, 24),
        (100, 30),
        (136, 40),
        (137, 43),
        (200, 60),
        (272, 80),
        (400, 50),
    ];
    let mut all = vec![View::new(1), View::new(2)];
    all.extend(sized.iter().map(|&(c, r)| View::sized(c, r)));
    all
}

/// The open sea at `share`: every sea pixel the ice leaves clear.
fn open_sea(view: &View, mask: &LandMask, share: u16) -> Vec<(i32, i32)> {
    let sea = sea_pixels(view, mask);
    sea.into_iter()
        .filter(|&p| !iced_px(view, share, p))
        .collect()
}

#[test]
fn full_ice_freezes_every_sea_pixel_at_every_size_and_both_zooms() {
    for view in views() {
        let mask = LandMask::new(&view);
        let layer = ice_layer(&view, &mask, ICE_FULL);
        for (x, y) in sea_pixels(&view, &mask) {
            assert!(iced_px(&view, ICE_FULL, (x, y)), "{x},{y} of {view:?}");
            let p = at(&layer, &view, x, y);
            assert!(p == Some(FILL) || p == Some(CRACK), "{x},{y}: {p:?}");
        }
    }
}

#[test]
fn full_ice_closes_the_harbour_and_the_fishing_grounds() {
    for k in [1, 2] {
        let view = View::new(k);
        for s in FISHING.iter().chain(&ANCHORAGE).chain(&PIER) {
            assert!(is_iced(&view, ICE_FULL, s.x, s.y), "{s:?}");
        }
        // On the way there the harbour, nearer the island, is still open water.
        for s in ANCHORAGE.iter().chain(&PIER) {
            assert!(!is_iced(&view, 300, s.x, s.y), "open at 300: {s:?}");
        }
    }
}

#[test]
fn a_share_past_full_is_full() {
    let view = View::new(1);
    let mask = LandMask::new(&view);
    assert_eq!(
        ice_layer(&view, &mask, 2000),
        ice_layer(&view, &mask, ICE_FULL)
    );
}

#[test]
fn the_pool_edge_crosses_the_centre_row_at_its_radius_give_or_take_the_ragged_edge() {
    let view = View::new(1);
    let shape = Shape::new(&view);
    for share in [200, 500, 800, 950, 980] {
        // On the centre row the ellipse distance is the straight one.
        let r = Fx::try_from(shape.radius(share)).unwrap_or(0);
        let iced = |dx: Fx| is_iced(&view, u16::try_from(share).unwrap_or(0), CX + dx, CY);
        let stray = fx(5);
        assert!(iced(-r - stray) && !iced(-r + stray), "left at {share}");
        assert!(iced(r + stray) && !iced(r - stray), "right at {share}");
    }
    assert_eq!(shape.radius(0), shape.far);
    assert_eq!(shape.radius(950), i64::from(fx(80)));
    assert_eq!(shape.radius(1000), 0);
}

#[test]
fn the_open_water_shrinks_at_every_step_to_nothing_at_full() {
    for view in [View::new(1), View::new(2), View::sized(272, 80)] {
        let mask = LandMask::new(&view);
        let open: Vec<usize> = (0..=20)
            .map(|i| open_sea(&view, &mask, i * 50).len())
            .collect();
        assert!(open.windows(2).all(|w| w[0] > w[1]), "{open:?}");
        assert_eq!(open[20], 0);
        // Steadily: no step of 5% up to the coast takes more than a fifth of the sea.
        let sea = sea_pixels(&view, &mask).len();
        assert!(open.windows(2).all(|w| (w[0] - w[1]) * 5 < sea), "{open:?}");
    }
}

/// The open pixels' extent along row `y`, or down column `x`: the first and last.
fn extent(open: &[(i32, i32)], row: Option<i32>, col: Option<i32>) -> Option<(i32, i32)> {
    let on: Vec<i32> = open
        .iter()
        .filter_map(|&(x, y)| match (row, col) {
            (Some(r), _) if y == r => Some(x),
            (_, Some(c)) if x == c => Some(y),
            _ => None,
        })
        .collect();
    Some((*on.iter().min()?, *on.iter().max()?))
}

#[test]
fn the_pool_is_round_and_centred_on_the_island_with_no_straight_sides() {
    for view in views() {
        let mask = LandMask::new(&view);
        let (cx, cy) = view.to_screen(CX, CY);
        for share in [500, 650, 800, 900] {
            let open = open_sea(&view, &mask, share);
            // Centred: as far to either side of the island's centre, and above and below it.
            let (x0, x1) = extent(&open, Some(cy), None).unwrap();
            assert!(((cx - x0) - (x1 - cx)).abs() <= 6, "{x0} {x1} at {share}");
            let (y0, y1) = extent(&open, None, Some(cx)).unwrap();
            assert!(((cy - y0) - (y1 - cy)).abs() <= 6, "{y0} {y1} at {share}");
            // Round: three quarters of the way to the top and bottom the pool is much
            // narrower than across the middle, and three quarters of the way to the sides
            // much shorter; a rectangle, rounded at the corners or not, is not.
            let wide = x1 - x0;
            for y in [cy - (cy - y0) * 3 / 4, cy + (y1 - cy) * 3 / 4] {
                let (a, b) = extent(&open, Some(y), None).unwrap();
                assert!(
                    (b - a) * 10 < wide * 8,
                    "row {y}: {a}..{b} of {wide} at {share}"
                );
            }
            let tall = y1 - y0;
            for x in [cx - (cx - x0) * 3 / 4, cx + (x1 - cx) * 3 / 4] {
                let (a, b) = extent(&open, None, Some(x)).unwrap();
                assert!(
                    (b - a) * 10 < tall * 8,
                    "col {x}: {a}..{b} of {tall} at {share}"
                );
            }
        }
    }
}

#[test]
fn the_open_water_is_one_pool() {
    for view in [View::new(1), View::new(2), View::sized(200, 60)] {
        let mask = LandMask::new(&view);
        // Past 900 the pool is smaller than the island, which cuts what is left of it.
        for share in [100, 400, 700, 900] {
            let open = open_sea(&view, &mask, share);
            let set: std::collections::HashSet<(i32, i32)> = open.iter().copied().collect();
            let mut seen = std::collections::HashSet::from([open[0]]);
            let mut todo = vec![open[0]];
            while let Some((x, y)) = todo.pop() {
                for (dx, dy) in [
                    (1, 0),
                    (-1, 0),
                    (0, 1),
                    (0, -1),
                    (1, 1),
                    (1, -1),
                    (-1, 1),
                    (-1, -1),
                ] {
                    let q = (x + dx, y + dy);
                    if set.contains(&q) && seen.insert(q) {
                        todo.push(q);
                    }
                }
            }
            assert_eq!(seen.len(), open.len(), "{share} in {view:?}");
        }
    }
}

#[test]
fn more_share_ices_strictly_more_and_never_thaws_a_pixel() {
    for view in views() {
        let mask = LandMask::new(&view);
        let sea = sea_pixels(&view, &mask);
        let mut before = vec![false; sea.len()];
        let mut count = 0;
        let step = if view.w == 272 { 10 } else { 100 };
        for share in (0..=ICE_FULL).step_by(step) {
            let now: Vec<bool> = sea.iter().map(|&p| iced_px(&view, share, p)).collect();
            for (i, (&b, &n)) in before.iter().zip(&now).enumerate() {
                assert!(!b || n, "{:?} opens at {share} in {view:?}", sea[i]);
            }
            // Strictly more at every hundred; the finer steps near full may change nothing.
            let c = now.iter().filter(|&&n| n).count();
            assert!(
                share % 100 != 0 || share == 0 || c > count,
                "{c} at {share} in {view:?}"
            );
            if share % 100 == 0 {
                count = c;
            }
            before = now;
        }
    }
}

#[test]
fn the_layer_draws_only_on_sea_and_paints_every_iced_sea_pixel() {
    for view in views() {
        let mask = LandMask::new(&view);
        for share in [300, 900, ICE_FULL] {
            let layer = ice_layer(&view, &mask, share);
            for y in 0..view.h {
                for x in 0..view.w {
                    let p = at(&layer, &view, x, y);
                    let sea = (view.hz + 1..=view.bottom).contains(&y) && !mask.is_land(x, y);
                    assert!(sea || p.is_none(), "{x},{y} is not sea");
                    if sea && iced_px(&view, share, (x, y)) {
                        assert!(p.is_some(), "{x},{y} is iced but bare");
                    }
                }
            }
        }
    }
}

#[test]
fn the_pack_has_fill_cracks_and_a_lighter_rim_against_open_water() {
    let view = View::new(1);
    let mask = LandMask::new(&view);
    let layer = ice_layer(&view, &mask, 600);
    let count = |c: Rgb| layer.iter().filter(|&&p| p == Some(c)).count();
    let (fill, crack, rim) = (count(FILL), count(CRACK), count(RIM));
    assert!(fill > 10 * crack && crack > 50, "{fill} {crack}");
    assert!(rim > 100, "{rim}");
    // Every rim pixel is iced and touches open sea.
    for (x, y) in sea_pixels(&view, &mask) {
        if at(&layer, &view, x, y) == Some(RIM) && iced_px(&view, 600, (x, y)) {
            let open = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                let q = (x + dx, y + dy);
                (view.hz + 1..=view.bottom).contains(&q.1)
                    && !mask.is_land(q.0, q.1)
                    && !iced_px(&view, 600, q)
            });
            assert!(open, "rim at {x},{y} is inland");
        }
    }
}

#[test]
fn loose_floes_lie_just_outside_the_edge() {
    let view = View::new(1);
    let mask = LandMask::new(&view);
    let layer = ice_layer(&view, &mask, 600);
    let mut floes = 0;
    for (x, y) in sea_pixels(&view, &mask) {
        if at(&layer, &view, x, y).is_some() && !iced_px(&view, 600, (x, y)) {
            floes += 1;
            // Within the band: the edge 12 world units further out, plus a floe's width,
            // would cover it.
            let (wx, wy) = view.to_world(x, y);
            assert!(
                within(&view, 600, BAND + fx(10), wx, wy),
                "floe at {x},{y} is far out"
            );
        }
    }
    assert!(floes > 30, "{floes}");
}

#[test]
fn the_layer_is_the_same_on_every_call() {
    let view = View::new(1);
    let mask = LandMask::new(&view);
    assert_eq!(ice_layer(&view, &mask, 600), ice_layer(&view, &mask, 600));
}

#[test]
fn a_thaw_strews_fading_floes_over_the_water_it_opened() {
    let view = View::new(1);
    let mask = LandMask::new(&view);
    let after = ice_layer(&view, &mask, 0);
    assert_eq!(thaw_layer(&view, &mask, 0, 0, 256), after);
    assert_eq!(
        thaw_layer(&view, &mask, 600, 600, 256),
        ice_layer(&view, &mask, 600)
    );
    let drawn = |l: &[Option<Rgb>]| l.iter().filter(|p| p.is_some()).count();
    let (fresh, late, gone) = (
        drawn(&thaw_layer(&view, &mask, 300, 900, 256)),
        drawn(&thaw_layer(&view, &mask, 300, 900, 51)),
        drawn(&thaw_layer(&view, &mask, 300, 900, 0)),
    );
    assert_eq!(gone, drawn(&ice_layer(&view, &mask, 300)));
    assert!(fresh > late && late > gone, "{fresh} {late} {gone}");
    // The floes lie in the thawed band or the loose band, not further out.
    let strewn = thaw_layer(&view, &mask, 300, 900, 256);
    for (x, y) in sea_pixels(&view, &mask) {
        let (wx, wy) = view.to_world(x, y);
        if at(&strewn, &view, x, y).is_some() {
            assert!(within(&view, 900, BAND + fx(10), wx, wy), "{x},{y}");
        }
    }
}

#[test]
fn the_layer_at_600_is_pinned_at_both_sizes() {
    let sums: Vec<u64> = [1, 2]
        .into_iter()
        .map(|k| {
            let view = View::new(k);
            pasted(&view, &ice_layer(&view, &LandMask::new(&view), 600)).checksum()
        })
        .collect();
    assert_eq!(
        sums,
        [7_567_375_838_952_125_933, 16_819_289_613_094_426_109]
    );
    let view = View::new(1);
    let layer = ice_layer(&view, &LandMask::new(&view), 600);
    assert_eq!(at(&layer, &view, 5, 100), Some(FILL), "pack fill");
    assert_eq!(at(&layer, &view, 0, 0), None, "sky");
    let (px, py) = view.to_screen(PIER[0].x, PIER[0].y + fx(3));
    assert_eq!(at(&layer, &view, px, py), None, "open water by the pier");
    assert_eq!(at(&layer, &view, 16, 81), Some(CRACK), "a crack");
}

#[test]
fn the_floes_strewn_by_a_thaw_are_pinned_in_number() {
    let view = View::new(1);
    let mask = LandMask::new(&view);
    let drawn = |kept| {
        let l = thaw_layer(&view, &mask, 300, 900, kept);
        l.iter().filter(|p| p.is_some()).count()
    };
    assert_eq!([drawn(256), drawn(128), drawn(0)], [10587, 7998, 4807]);
}

/// Every pixel's zone, worked out from its spot and from its distance alone, over windows of
/// several shapes and over shares, rises and thaws.
#[test]
fn the_distance_alone_tells_the_zone_where_it_is_trusted() {
    let sizes = [
        (40u16, 12u16),
        (80, 24),
        (136, 40),
        (137, 43),
        (300, 90),
        (408, 120),
    ];
    let shares = [0u16, 1, 7, 100, 333, 640, 899, 950, 951, 990, 999, 1000];
    for (cols, rows) in sizes {
        let view = View::sized(cols, rows);
        let mask = LandMask::new(&view);
        for &share in &shares {
            for &from in &[share, 1000, 640, 100] {
                let from = from.max(share);
                assert_eq!(
                    zones_with(&view, &mask, share, from, true),
                    zones_with(&view, &mask, share, from, false),
                    "{cols}x{rows} share {share} from {from}"
                );
            }
        }
    }
}

#[test]
fn the_distances_that_decide_a_zone_leave_a_margin_for_the_edge_to_stray_in() {
    let outer = Field {
        radius: 12_800,
        grow: 3_072,
    };
    let pack = Field {
        radius: 25_600,
        grow: 0,
    };
    let sure = Sure::new(&outer, Some(&pack));
    // 3 * (the stray 1,025 + the grow + 1/128 of the radius + 16) short of, or past, the radius.
    assert_eq!(
        sure.clear,
        (12_800 - 3 * (1_025 + 3_072 + 100 + 16)) as u64 * 161
    );
    assert_eq!(
        sure.pack,
        Some((25_600 + 3 * (1_025 + 200 + 16)) as u64 * 29_323)
    );
    let tight = Sure::new(
        &Field {
            radius: 5_000,
            grow: 3_072,
        },
        None,
    );
    assert_eq!(
        tight.clear, 0,
        "a margin wider than the radius decides nothing"
    );
    assert_eq!(tight.pack, None);
}

/// How many of `view`'s pixels `zones` works the spot out of.
fn worked_out(view: &View, mask: &LandMask, share: u16, from: u16) -> (u64, u64) {
    WORKED_OUT.with(|n| n.set(0));
    zones_with(view, mask, share, from, true);
    let all = u64::try_from(view.w * view.h).unwrap_or(1);
    (WORKED_OUT.with(std::cell::Cell::get), all)
}

#[test]
fn most_pixels_are_told_from_their_distance_and_only_the_ring_round_the_edge_is_worked_out() {
    let view = View::sized(408, 120);
    let mask = LandMask::new(&view);
    // A share and a thaw whose rings sit well inside the window. Measured at 408 x 120: 6.8% of
    // the pixels at 640; a shortcut that never fires works out all of them.
    for (share, from, most) in [(640, 640, 12), (333, 333, 12), (640, 900, 40)] {
        let (spots, all) = worked_out(&view, &mask, share, from);
        assert!(spots * 100 < all * most, "{share} {from}: {spots} of {all}");
    }
    let (none, _) = worked_out(&view, &mask, 0, 0);
    assert_eq!(none, 0, "no ice, no spot");
}

#[test]
fn a_big_window_has_every_zone_as_the_full_rule_has_it() {
    let view = View::sized(540, 160);
    let mask = LandMask::new(&view);
    for share in [0u16, 333, 640, 990] {
        for from in [share, 1000] {
            assert_eq!(
                zones_with(&view, &mask, share, from, true),
                zones_with(&view, &mask, share, from, false),
                "540x160 share {share} from {from}"
            );
        }
    }
}
