//! Tests for `shore`.

use super::*;

/// The layers a test paints: snow, harbour, or both.
#[derive(Clone, Copy)]
enum Layer {
    /// `paint_snow` only.
    Snow,
    /// `paint_harbour` only.
    Harbour,
    /// Snow, then harbour.
    Both,
}

/// A black canvas of the view's size with the chosen layers painted on it.
fn painted(k: i32, layer: Layer) -> (Canvas, View, LandMask) {
    let view = View::new(k);
    let mask = LandMask::new(&view);
    let mut c = Canvas::new(view.w, view.h);
    if matches!(layer, Layer::Snow | Layer::Both) {
        paint_snow(&mut c, &view, &mask);
    }
    if matches!(layer, Layer::Harbour | Layer::Both) {
        paint_harbour(&mut c, &view, &mask);
    }
    (c, view, mask)
}

/// Integer brightness, 0..=255.
fn luma(p: Rgb) -> u32 {
    (u32::from(p.r) * 299 + u32::from(p.g) * 587 + u32::from(p.b) * 114) / 1000
}

/// The pixel, black when outside.
fn px(c: &Canvas, x: i32, y: i32) -> Rgb {
    c.get(x, y).unwrap_or_default()
}

/// Whether any pixel above or on the horizon row is not black.
fn touches_sky(c: &Canvas, view: &View) -> bool {
    (0..=view.hz).any(|y| (0..view.w).any(|x| px(c, x, y) != Rgb::default()))
}

#[test]
fn tables_match_the_art_calls() {
    // One wharf on each flank, at the height of the berths 12 units north of it (ADR 0039).
    assert_eq!(
        WHARVES,
        &[(fx(34), fx(82), fx(77)), (fx(204), fx(240), fx(77)),]
    );
    // The mole at i = 0, 9, .. 45 of 46 steps: the shore, the bend, then east to the tip.
    assert_eq!(BREAKWATER.len(), 6);
    let sampled: Vec<(Fx, Fx)> = (0..6).map(|j| mole_point(9 * j)).collect();
    assert_eq!(BREAKWATER, &sampled[..]);
    assert_eq!(mole_point(0), (fx(92), fx(98)));
    assert_eq!(mole_point(9), (fx(96), fx(131)));
    assert_eq!(mole_point(45), (fx(244), fx(131)));
}

#[test]
fn snow_covers_the_land_and_only_the_land() {
    for k in [1, 2] {
        let (c, view, mask) = painted(k, Layer::Snow);
        let (mut land, mut bright) = (0, 0);
        for y in view.hz + 1..=view.bottom {
            for x in 0..view.w {
                if mask.is_land(x, y) {
                    land += 1;
                    bright += i32::from(luma(px(&c, x, y)) > 120);
                }
            }
        }
        assert!(land > 1000, "k={k}: land {land}");
        assert!(bright * 10 >= land * 9, "k={k}: {bright} of {land} bright");
        assert!(!touches_sky(&c, &view), "k={k}");
        // A sea pixel far from every shore stays black.
        assert_eq!(px(&c, 4, view.hz + 12), Rgb::default());
    }
}

#[test]
fn every_lamp_is_lit_after_both_layers_in_scene_order() {
    for k in [1, 2] {
        let (c, view, _) = painted(k, Layer::Both);
        for &(wx, wy) in &LAMPS {
            let (lx, ly) = view.to_screen(wx, wy);
            let post = px(&c, lx, ly - 1);
            assert!(
                post.r >= 52 && post.r > post.b,
                "k={k} post {lx},{ly}: {post:?}"
            );
            let flame = px(&c, lx, ly - view.len(fx(4), 2) - 1);
            assert!(
                flame.r == 255 && flame.g >= 214 && flame.r > flame.b,
                "k={k} flame at {lx},{ly}: {flame:?}"
            );
        }
    }
}

#[test]
fn snow_alone_draws_no_lamps() {
    let (c, view, _) = painted(1, Layer::Snow);
    let (lx, ly) = view.to_screen(LAMPS[0].0, LAMPS[0].1);
    assert_ne!(px(&c, lx, ly - 1), Rgb::new(52, 40, 30));
}

#[test]
fn paths_are_trodden() {
    let (c, view, mask) = painted(1, Layer::Snow);
    // A bend of the east path, on land: the path colour is mixed into the snow.
    let bend = PATHS[2][1];
    let (mx, my) = view.to_screen(bend.0, bend.1);
    assert!(mask.is_land(mx, my));
    let p = px(&c, mx, my);
    assert!(luma(p) < luma(SNOW_SHADE) && luma(p) > 100, "{p:?}");
}

#[test]
fn crag_pixels_are_paler_than_plain_snow_in_the_same_shade() {
    let (c, view, mask) = painted(1, Layer::Snow);
    let found = (view.hz + 1..=view.bottom)
        .any(|y| (0..view.w).any(|x| mask.is_crag(x, y) && luma(px(&c, x, y)) > 215));
    assert!(found);
}

#[test]
fn rock_face_darkens_under_the_crag() {
    let (c, view, mask) = painted(1, Layer::Snow);
    // The row under the crag's south edge is rock, far darker than snow.
    let dark = (view.hz + 1..view.bottom - 4).any(|y| {
        (0..view.w).any(|x| {
            mask.is_crag(x, y)
                && !mask.is_crag(x, y + 1)
                && mask.is_land(x, y + 2)
                && luma(px(&c, x, y + 3)) < 120
        })
    });
    assert!(dark);
}

#[test]
fn quay_timber_edges_the_bay_and_cliff_edges_the_rest() {
    let (c, view, mask) = painted(1, Layer::Snow);
    let (mut quay, mut cliff) = (0, 0);
    for y in view.hz + 1..view.bottom - 3 {
        for x in 0..view.w {
            if !mask.is_land(x, y) || mask.is_land(x, y + 1) {
                continue;
            }
            let p = px(&c, x, y + 1);
            let (wx, wy) = view.to_world(x, y);
            if inside(wx, wy + fx(2), &BAY, 0, frac(5, 2)) {
                quay += i32::from(p == Rgb::new(156, 120, 80));
            } else {
                cliff += i32::from(p == Rgb::new(158, 176, 208));
            }
        }
    }
    assert!(quay > 10, "quay {quay}");
    assert!(cliff > 75, "cliff {cliff}");
}

#[test]
fn harbour_draws_at_every_wharf_and_leaves_the_sky() {
    for k in [1, 2] {
        let (c, view, _) = painted(k, Layer::Harbour);
        for &(x0, x1, wy) in WHARVES {
            let (xa, y) = view.to_screen(x0, wy);
            let (xb, _) = view.to_screen(x1, wy);
            for x in [xa, i32::midpoint(xa, xb), xb] {
                let near = (y - 3..=y + 3).any(|yy| px(&c, x, yy) != Rgb::default());
                assert!(near, "k={k}: nothing near wharf pixel {x},{y}");
            }
        }
        assert!(!touches_sky(&c, &view));
    }
}

#[test]
fn a_wharfs_pixels_are_its_cap_row_and_its_deck_from_end_to_end_and_all_painted() {
    for (k, deck) in [(1, 1), (2, 2)] {
        let (c, view, _) = painted(k, Layer::Harbour);
        for &(x0, x1, wy) in WHARVES {
            let ((xa, y), (xb, _)) = (view.to_screen(x0, wy), view.to_screen(x1, wy));
            let pixels = wharf_pixels(&view, (x0, x1, wy));
            // One row of cap above the deck, which is one row at the coarse zoom and two at the fine.
            assert_eq!(
                pixels.len(),
                usize::try_from((xb - xa + 1) * (deck + 1)).unwrap_or(0)
            );
            let rows = pixels.iter().map(|p| p.1);
            assert_eq!(
                (rows.clone().min(), rows.max()),
                (Some(y - 1), Some(y + deck - 1)),
                "k={k}"
            );
            let cols = pixels.iter().map(|p| p.0);
            assert_eq!(
                (cols.clone().min(), cols.max()),
                (Some(xa), Some(xb)),
                "k={k}"
            );
            for &(x, row) in &pixels {
                assert_ne!(px(&c, x, row), Rgb::default(), "k={k}: {x},{row} unpainted");
            }
        }
    }
}

#[test]
fn harbour_leaves_the_far_sea_alone() {
    let (c, view, _) = painted(1, Layer::Harbour);
    assert_eq!(px(&c, 4, view.hz + 12), Rgb::default());
    assert_eq!(px(&c, view.w - 4, view.bottom - 5), Rgb::default());
}

#[test]
fn piers_are_planked_and_wharves_have_a_snow_cap() {
    let (c, view, _) = painted(1, Layer::Harbour);
    let (px0, py0, py1, _) = PIERS[0];
    let (x0, ya) = view.to_screen(px0, py0);
    let (_, yb) = view.to_screen(px0, py1);
    let mid = i32::midpoint(ya, yb);
    let p = px(&c, x0 + 1, mid);
    assert!(p.r > p.b && p.r > 90, "plank {p:?}");
    let (wx, wy) = view.to_screen(WHARVES[0].0, WHARVES[0].2);
    let capped = (wx..wx + 20).any(|x| px(&c, x, wy - 1) == SNOW);
    assert!(capped);
}

#[test]
fn the_mole_tip_carries_a_green_light() {
    let (c, view, _) = painted(1, Layer::Harbour);
    let (gx, gy) = view.to_screen(MOLE_TIP.0, MOLE_TIP.1);
    let tip = px(&c, gx, gy - view.len(fx(5), 2) - 1);
    assert!(tip.g > 200 && tip.r < 120, "{tip:?}");
}

#[test]
fn painting_is_pure_and_pinned() {
    let mut sums = Vec::new();
    for (k, layer) in [
        (1, Layer::Both),
        (2, Layer::Both),
        (1, Layer::Snow),
        (1, Layer::Harbour),
    ] {
        let (a, ..) = painted(k, layer);
        let (b, ..) = painted(k, layer);
        assert_eq!(a, b);
        sums.push(a.checksum());
    }
    assert_eq!(
        sums,
        [
            16_788_085_324_871_959_173,
            1_088_232_474_008_859_108,
            10_148_380_930_677_176_922,
            700_580_649_388_335_517
        ]
    );
}
