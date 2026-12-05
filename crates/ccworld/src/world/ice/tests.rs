use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::fixed::{Fx, fx};
use super::super::geo::{LandMask, View};
use super::super::layout::{ANCHORAGE, FISHING, PIER};
use super::{BAND, CRACK, FILL, ICE_FULL, RIM, ice_layer, is_iced, thaw_layer, within};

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

#[test]
fn full_ice_covers_the_fishing_grounds_and_leaves_the_harbour_open() {
    for k in [1, 2] {
        let view = View::new(k);
        for s in FISHING {
            assert!(is_iced(&view, ICE_FULL, s.x, s.y), "fishing {s:?}");
        }
        for s in ANCHORAGE.iter().chain(&PIER) {
            assert!(!is_iced(&view, ICE_FULL, s.x, s.y), "open {s:?}");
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
fn full_ice_reaches_its_marks_on_each_side_give_or_take_the_ragged_edge() {
    let view = View::new(1);
    let iced = |wx: i32, wy: i32| is_iced(&view, ICE_FULL, fx(wx), fx(wy));
    // Marks: x 15 from the left, 278 from the right, y 8 from the horizon, 192 from the
    // bottom; the edge strays at most 4 world units either way.
    assert!(iced(10, 100) && !iced(20, 100), "left");
    assert!(iced(283, 100) && !iced(273, 100), "right");
    assert!(iced(136, 3) && !iced(136, 13), "top");
    assert!(iced(136, 197) && !iced(136, 187), "bottom");
}

#[test]
fn the_reach_grows_in_proportion_to_the_share() {
    let view = View::new(1);
    // The left edge is at world x -125.6; half the 140.6 reach ends near -55.
    assert!(is_iced(&view, 500, fx(-62), fx(100)));
    assert!(!is_iced(&view, 500, fx(-48), fx(100)));
    assert!(is_iced(&view, 100, fx(-118), fx(100)));
    assert!(!is_iced(&view, 100, fx(-104), fx(100)));
}

#[test]
fn the_corners_are_rounded_into_the_open_water() {
    let view = View::new(1);
    // Just outside both straight edges near the top-left corner: open on either edge alone
    // (x 25 is clear of 15 + 4, y 12.5 of 8 + 4), iced by the corner's rounding.
    let (wx, wy): (Fx, Fx) = (fx(25), fx(12) + 128);
    assert!(is_iced(&view, ICE_FULL, wx, wy));
    assert!(
        !is_iced(&view, ICE_FULL, wx, fx(40)),
        "far from the top edge"
    );
    assert!(
        !is_iced(&view, ICE_FULL, fx(60), wy),
        "far from the left edge"
    );
}

#[test]
fn more_share_ices_strictly_more_and_never_thaws_a_pixel() {
    let view = View::new(1);
    let mask = LandMask::new(&view);
    let sea = sea_pixels(&view, &mask);
    let counts: Vec<usize> = [0, 250, 500, 750, 1000]
        .iter()
        .map(|&s| sea.iter().filter(|&&p| iced_px(&view, s, p)).count())
        .collect();
    assert!(counts.windows(2).all(|w| w[0] < w[1]), "{counts:?}");
    assert_eq!(counts[0], 0);
    for &p in &sea {
        if iced_px(&view, 500, p) {
            assert!(iced_px(&view, 750, p), "{p:?}");
        }
    }
}

#[test]
fn the_layer_draws_only_on_sea_and_paints_every_iced_sea_pixel() {
    let view = View::new(1);
    let mask = LandMask::new(&view);
    let layer = ice_layer(&view, &mask, ICE_FULL);
    for y in 0..view.h {
        for x in 0..view.w {
            let p = at(&layer, &view, x, y);
            let sea = (view.hz + 1..=view.bottom).contains(&y) && !mask.is_land(x, y);
            assert!(sea || p.is_none(), "{x},{y} is not sea");
            if sea && iced_px(&view, ICE_FULL, (x, y)) {
                assert!(p.is_some(), "{x},{y} is iced but bare");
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
        [16_120_311_139_838_804_721, 4_982_788_198_040_906_187]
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
    assert_eq!([drawn(256), drawn(128), drawn(0)], [8842, 7959, 6929]);
}
