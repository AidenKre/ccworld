//! The lighthouse's box and the pressed ring, on a black canvas.

use super::*;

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

#[test]
fn the_box_runs_from_above_the_lantern_to_the_foot_of_the_tower() {
    let coarse = View::new(1);
    assert_eq!(lighthouse_box(&coarse, (137, 60)), (133, 52, 141, 81));
    let fine = View::new(2);
    assert_eq!(lighthouse_box(&fine, (274, 120)), (266, 103, 282, 162));
}
