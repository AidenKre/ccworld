//! Tests of the selection marker's blink, shape, place and reserved cells.

use super::*;
use crate::ui::labels::{MIN_COLS, MIN_ROWS};

const SEA: Rgb = Rgb::new(10, 22, 40);

/// The box of a ship 40 pixels wide and 20 tall.
const BODY: Rect = Rect {
    x0: 40,
    y0: 60,
    x1: 79,
    y1: 79,
};

/// What `Marker::round` makes of `BODY` at zoom 1, held between rows 4 and 150.
fn marker() -> Marker {
    Marker::round(BODY, 1, (4, 150))
}

/// A sea-coloured canvas with the marker painted on it in `colour`.
fn painted(m: &Marker, colour: Rgb) -> Canvas {
    let mut canvas = Canvas::new(272, 160);
    canvas.rect((0, 0), (271, 159), SEA, 256);
    m.paint(&mut canvas, colour);
    canvas
}

fn px(c: &Canvas, x: i32, y: i32) -> Rgb {
    c.get(x, y).expect("inside the canvas")
}

/// A rough brightness, enough to compare two colours of the marker.
fn light(c: Rgb) -> u32 {
    2 * u32::from(c.r) + 5 * u32::from(c.g) + u32::from(c.b)
}

#[test]
fn the_marker_is_lit_for_three_frames_and_dim_for_two_each_second() {
    let lit: Vec<bool> = (0..10).map(|f| is_lit(f * FRAME_MS)).collect();
    assert_eq!(
        lit,
        [
            true, true, true, false, false, true, true, true, false, false
        ]
    );
    // A phase is whole frames: the change comes at the frame, not before.
    assert!(is_lit(599) && !is_lit(600));
    assert!(!is_lit(999) && is_lit(1_000));
    assert_eq!(CYCLE_FRAMES * FRAME_MS, 1_000);
    assert_eq!((colour(0), colour(600)), (LIT, DIM));
    assert_eq!((colour(1_000), colour(1_999)), (LIT, DIM));
}

#[test]
fn the_dim_phase_is_far_darker_than_the_lit_one_and_both_are_warm() {
    assert!(light(LIT) >= 3 * light(DIM), "{LIT:?} {DIM:?}");
    for c in [LIT, DIM] {
        assert!(c.r > c.g && c.g > c.b, "{c:?}");
        assert!(c.r >= 100);
    }
    // Saturated: no blue at all.
    assert_eq!((LIT.b, DIM.b), (0, 0));
}

#[test]
fn the_brackets_are_four_corners_with_arms_of_bars() {
    let m = marker();
    // Gap 2 and bar 2 across, gap 1 and bar 2 down, at zoom 1.
    assert_eq!(
        m.outer,
        Rect {
            x0: 36,
            y0: 57,
            x1: 83,
            y1: 82
        }
    );
    let c = painted(&m, LIT);
    // Top left: six across the top, five down the side, two thick.
    for (x, y) in [(36, 57), (41, 58), (37, 61), (36, 57)] {
        assert_eq!(px(&c, x, y), LIT, "{x},{y}");
    }
    for (x, y) in [(42, 57), (36, 62), (38, 59), (60, 57), (36, 70)] {
        assert_ne!(px(&c, x, y), LIT, "{x},{y}");
    }
    // The other three corners are its mirror images.
    for (x, y) in [
        (83, 57),
        (78, 58),
        (82, 61),
        (36, 82),
        (41, 81),
        (83, 82),
        (78, 81),
    ] {
        assert_eq!(px(&c, x, y), LIT, "{x},{y}");
    }
    // Nothing of the ship's own box is covered.
    for y in 60..=79 {
        for x in 40..=79 {
            assert_eq!(px(&c, x, y), SEA, "{x},{y}");
        }
    }
}

#[test]
fn the_dim_phase_repaints_the_bars_only() {
    let m = marker();
    let (lit, dim) = (painted(&m, LIT), painted(&m, DIM));
    assert_eq!(px(&dim, 36, 57), DIM);
    assert_ne!(px(&lit, 36, 57), px(&dim, 36, 57));
    // The dark edge under the bars is the same in both.
    assert_eq!(px(&lit, 35, 56), px(&dim, 35, 56));
    assert_ne!(px(&lit, 35, 56), SEA);
    assert_eq!(px(&lit, 33, 56), SEA);
}

#[test]
fn the_outer_box_is_symmetric_about_the_ship_at_both_zooms() {
    let bodies = [
        BODY,
        Rect {
            x0: 100,
            y0: 70,
            x1: 130,
            y1: 95,
        },
        Rect {
            x0: 33,
            y0: 40,
            x1: 100,
            y1: 99,
        },
    ];
    for k in [1, 2] {
        for body in bodies {
            let m = Marker::round(body, k, (0, 1_000));
            assert_eq!(m.outer.x0 + m.outer.x1, body.x0 + body.x1, "k={k} {body:?}");
            assert_eq!(m.outer.y0 + m.outer.y1, body.y0 + body.y1, "k={k} {body:?}");
            assert_eq!(m.painted().x0 + m.painted().x1, body.x0 + body.x1);
            assert_eq!(m.painted().y0 + m.painted().y1, body.y0 + body.y1);
        }
    }
    // Twice the size at the fine zoom: bars 4 across, gap 4 and 2 round the body.
    let fine = Marker::round(BODY, 2, (0, 1_000));
    assert_eq!((fine.outer.x0, fine.outer.x1), (32, 87));
    assert_eq!((fine.outer.y0, fine.outer.y1), (54, 85));
}

#[test]
fn the_brackets_never_leave_the_rows_they_are_held_between() {
    let high = Marker::round(
        Rect {
            x0: 40,
            y0: 2,
            x1: 79,
            y1: 20,
        },
        1,
        (4, 150),
    );
    assert_eq!(high.outer.y0, 4);
    let low = Marker::round(
        Rect {
            x0: 40,
            y0: 140,
            x1: 79,
            y1: 158,
        },
        1,
        (4, 150),
    );
    assert_eq!(low.outer.y1, 150);
    // The arms of a small box stay apart: an arm is at most a third of a side.
    let small = Marker::round(
        Rect {
            x0: 50,
            y0: 50,
            x1: 53,
            y1: 53,
        },
        1,
        (0, 150),
    );
    let c = painted(&small, LIT);
    let lit_across = (small.outer.x0..=small.outer.x1)
        .filter(|&x| px(&c, x, small.outer.y0) == LIT)
        .count();
    assert!(lit_across < usize::try_from(small.outer.x1 - small.outer.x0 + 1).unwrap_or(0));
}

#[test]
fn the_reserved_cells_are_the_ones_the_bars_and_their_edge_touch() {
    let m = marker();
    let cells = m.cells((2, 4), (136, 40));
    // Top left bar spans x 35..=42 and y 56..=59: columns 17 to 21, rows 14 to 14.
    for at in [(17, 14), (21, 14)] {
        assert!(cells.contains(&at), "{at:?} in {cells:?}");
    }
    // The middle of a side and the ship itself are free.
    for at in [(30, 14), (30, 20), (45, 18), (30, 17)] {
        assert!(!cells.contains(&at), "{at:?}");
    }
    let mut seen = cells.clone();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), cells.len(), "each cell once");
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    m.reserve(&mut grid, (2, 4));
    assert_eq!(grid.cells().len(), cells.len());
    assert!(
        grid.cells()
            .iter()
            .all(|c| c.2 == crate::ui::labels::RESERVED)
    );
}

#[test]
fn reserving_keeps_the_text_already_on_the_grid() {
    let m = marker();
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    let (col, row) = m.cells((2, 4), (136, 40))[0];
    grid.put(
        col,
        row,
        &[("x".to_string(), crate::ui::text::Tone::Bright)],
    );
    m.reserve(&mut grid, (2, 4));
    assert_eq!(grid.get(col, row).map(|c| c.0), Some('x'));
}
