//! The lighthouse's box and the pressed ring, on a black canvas.

use super::*;
use crate::world::geo::LIGHT;

const BLACK: Rgb = Rgb::new(0, 0, 0);
const AT: (i32, i32) = (60, 60);

fn ring(k: i32, age_ms: u64) -> Canvas {
    let mut c = Canvas::new(121, 121);
    paint_pulse(&mut c, &View::new(k), AT, age_ms);
    c
}

/// The first and last lit pixel of the middle row, counted rightward from the centre.
fn lit(c: &Canvas) -> Option<(i32, i32)> {
    let on: Vec<i32> = (0..=60)
        .filter(|&dx| c.get(AT.0 + dx, AT.1) != Some(BLACK))
        .collect();
    Some((*on.first()?, *on.last()?))
}

#[test]
fn the_ring_leaves_the_lamp_and_widens() {
    assert_eq!(lit(&ring(1, 0)), Some((2, 3)));
    assert_eq!(lit(&ring(1, 600)), Some((11, 12)));
    assert_eq!(lit(&ring(1, 1_100)), Some((18, 19)));
    assert_eq!(lit(&ring(2, 600)), Some((21, 24)));
}

#[test]
fn the_ring_is_round_and_hollow() {
    let c = ring(1, 600);
    for (dx, dy) in [(12, 0), (-12, 0), (0, 12), (0, -12)] {
        assert_ne!(c.get(AT.0 + dx, AT.1 + dy), Some(BLACK), "{dx},{dy}");
    }
    for (dx, dy) in [(0, 0), (10, 0), (13, 0), (12, 12)] {
        assert_eq!(c.get(AT.0 + dx, AT.1 + dy), Some(BLACK), "{dx},{dy}");
    }
}

#[test]
fn the_ring_fades_and_is_gone_at_the_end() {
    assert_eq!(ring(1, 0).get(AT.0 + 3, AT.1), Some(RING));
    let half = ring(1, 600).get(AT.0 + 12, AT.1).unwrap_or(BLACK);
    assert!((126..=129).contains(&half.r), "{half:?}");
    assert_eq!(lit(&ring(1, PULSE_MS)), None);
    assert_eq!(lit(&ring(1, u64::MAX)), None);
}

/// The box the keeper's label stands under, as (left, top, right, base) in picture pixels: the
/// tower and the lantern's roof of the lighthouse whose lamp is at `lamp`.
fn tower_box(view: &View, lamp: (i32, i32)) -> (i32, i32, i32, i32) {
    let half = view.len(fx(8), 3);
    let top = lamp.1 - view.len(fx(16), 6);
    let base = view.to_screen(LIGHT.0, LIGHT.1).1;
    (lamp.0 - half, top, lamp.0 + half, base)
}

#[test]
fn the_box_runs_from_above_the_lantern_to_the_foot_of_the_tower() {
    let coarse = View::new(1);
    assert_eq!(tower_box(&coarse, (137, 60)), (133, 52, 141, 81));
    let fine = View::new(2);
    assert_eq!(tower_box(&fine, (274, 120)), (266, 103, 282, 162));
}

/// The box of what the scene paints over the sea round the lighthouse, from the mast tip down to
/// the rail (the island's snow lies below it) and no further than 12 columns from its lamp:
/// the lantern, roof, mast and rail.
fn painted_lighthouse(k: i32) -> (Rect, (i32, i32)) {
    use super::super::geo::LandMask;
    use super::super::things::paint_things;
    let view = View::new(k);
    let mask = LandMask::new(&view);
    let mut c = Canvas::new(view.w, view.h);
    let sea = Rgb::new(10, 20, 40);
    c.rect((0, 0), (view.w - 1, view.h - 1), sea, 256);
    let lamp = paint_things(&mut c, &view, &mask);
    let body = lighthouse_body(&view, lamp);
    let tall = view.len(fx(37), 1);
    let mut found: Option<Rect> = None;
    for y in 0..body.y1 - tall {
        for x in lamp.0 - 12..=lamp.0 + 12 {
            if c.get(x, y).is_some_and(|p| p != sea) {
                let here = Rect {
                    x0: x,
                    y0: y,
                    x1: x,
                    y1: y,
                };
                found = Some(found.map_or(here, |f| f.union(here)));
            }
        }
    }
    (found.expect("a lighthouse is painted"), lamp)
}

#[test]
fn the_body_is_the_tower_from_the_mast_tip_to_the_foot_and_centred_on_the_lamp() {
    for k in [1, 2] {
        let (painted, lamp) = painted_lighthouse(k);
        let body = lighthouse_body(&View::new(k), lamp);
        // Over the rail the scene paints the lantern's roof and the mast: the box starts at the
        // mast's tip and is as wide as the rail.
        assert_eq!(
            (body.y0, body.x0, body.x1),
            (painted.y0, painted.x0, painted.x1),
            "k={k}"
        );
        assert_eq!(body.x0 + body.x1, 2 * lamp.0, "k={k}");
        // It is a good deal narrower than the box the keeper's label stands over.
        let (b0, _, b1, _) = tower_box(&View::new(k), lamp);
        assert!(body.x1 - body.x0 < b1 - b0, "k={k}");
        // The foot is the box's base, the tower's own last row.
        assert_eq!(body.y1, tower_box(&View::new(k), lamp).3, "k={k}");
    }
}
