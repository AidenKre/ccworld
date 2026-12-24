//! Tests of the selection marker's blink, shape, place and reserved cells.

use super::*;
use crate::render::octant::two_colours;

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

/// A sea-coloured canvas with the marker painted on it in `phase`.
fn painted(m: &Marker, phase: Phase) -> Canvas {
    let mut canvas = Canvas::new(272, 160);
    canvas.rect((0, 0), (271, 159), SEA, 256);
    m.paint(&mut canvas, phase);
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
fn a_blink_is_a_flare_frame_two_at_rest_and_two_stepped_in_each_second() {
    let seen: Vec<Phase> = (0..10).map(|f| phase(f * FRAME_MS)).collect();
    let (f, l, d) = (Phase::Flare, Phase::Lit, Phase::Dim);
    assert_eq!(seen, [f, l, l, d, d, f, l, l, d, d]);
    // A phase is whole frames: the change comes at the frame, not before.
    assert_eq!((phase(199), phase(200)), (f, l));
    assert_eq!((phase(599), phase(600)), (l, d));
    assert_eq!((phase(999), phase(1_000)), (d, f));
    assert_eq!(CYCLE_FRAMES * FRAME_MS, 1_000);
    assert_eq!((colour(0), colour(200), colour(600)), (FLARE, LIT, DIM));
    assert_eq!((colour(1_000), colour(1_999)), (FLARE, DIM));
}

#[test]
fn every_phase_is_a_saturated_neon_orange_and_the_pulse_is_mild() {
    for c in [FLARE, LIT, DIM] {
        // Full red, a green that keeps it orange and not yellow or brown, hardly any blue.
        assert_eq!(c.r, 255, "{c:?}");
        assert!((100..=190).contains(&c.g), "{c:?}");
        assert!(c.b <= 40, "{c:?}");
    }
    // Brighter at the flare, then at rest, then in: the order of the phases.
    assert!(light(FLARE) > light(LIT) && light(LIT) > light(DIM));
    // Mild: the deepest is more than 70% as bright as the brightest, so it never falls towards
    // brown (the earlier dim, (120, 50, 0), was a third of the lit one).
    assert!(10 * light(DIM) > 7 * light(FLARE), "{FLARE:?} {DIM:?}");
    assert!(10 * light(DIM) > 8 * light(LIT), "{LIT:?} {DIM:?}");
}

#[test]
fn the_brackets_are_thin_corners_with_arms_one_pixel_across() {
    let m = marker();
    // Gap 3 and bar 1 across, gap 2 and bar 1 down, at zoom 1.
    assert_eq!(
        m.outer,
        Rect {
            x0: 36,
            y0: 57,
            x1: 83,
            y1: 82
        }
    );
    let c = painted(&m, Phase::Lit);
    // Top left: five across the top and four down the side, one thick.
    for (x, y) in [(36, 57), (40, 57), (36, 60)] {
        assert_eq!(px(&c, x, y), LIT, "{x},{y}");
    }
    for (x, y) in [(41, 57), (36, 61), (37, 58), (60, 57), (36, 70), (35, 56)] {
        assert_eq!(px(&c, x, y), SEA, "{x},{y}");
    }
    // The other three corners are its mirror images.
    for (x, y) in [
        (83, 57),
        (79, 57),
        (83, 60),
        (36, 82),
        (40, 82),
        (36, 79),
        (83, 82),
        (79, 82),
        (83, 79),
    ] {
        assert_eq!(px(&c, x, y), LIT, "{x},{y}");
    }
    // Nothing of the ship's own box is covered, and nothing is edged in dark.
    for y in 60..=79 {
        for x in 40..=79 {
            assert_eq!(px(&c, x, y), SEA, "{x},{y}");
        }
    }
}

#[test]
fn the_flare_paints_where_the_lit_phase_does_in_its_own_colour() {
    let m = marker();
    let (lit, flare) = (painted(&m, Phase::Lit), painted(&m, Phase::Flare));
    assert_eq!(px(&flare, 36, 57), FLARE);
    assert_eq!(px(&flare, 40, 57), FLARE);
    for y in 50..=90 {
        for x in 30..=90 {
            assert_eq!(px(&lit, x, y) == SEA, px(&flare, x, y) == SEA, "{x},{y}");
        }
    }
}

#[test]
fn the_dim_phase_steps_one_pixel_in_and_leaves_the_lit_places_bare() {
    let m = marker();
    let dim = painted(&m, Phase::Dim);
    assert_eq!(
        m.outer_in(Phase::Dim),
        Rect {
            x0: 37,
            y0: 58,
            x1: 82,
            y1: 81
        }
    );
    assert_eq!(m.outer_in(Phase::Lit), m.outer);
    assert_eq!(m.outer_in(Phase::Flare), m.outer);
    for (x, y) in [(37, 58), (41, 58), (37, 61), (82, 58), (82, 81), (78, 81)] {
        assert_eq!(px(&dim, x, y), DIM, "{x},{y}");
    }
    // The corner pixel of the lit position is bare now.
    for (x, y) in [(36, 57), (83, 82), (36, 82), (83, 57)] {
        assert_eq!(px(&dim, x, y), SEA, "{x},{y}");
    }
    // At zoom 2 it steps in two pixels, as the bars are two across.
    let fine = Marker::round(BODY, 2, (0, 1_000));
    let (o, i) = (fine.outer, fine.outer_in(Phase::Dim));
    assert_eq!(
        (i.x0 - o.x0, i.y0 - o.y0, o.x1 - i.x1, o.y1 - i.y1),
        (2, 2, 2, 2)
    );
}

#[test]
fn a_box_held_too_short_to_step_in_stays_where_it_is() {
    // Rows 50 to 53 leave a box four pixels tall: no room for bars a step apart.
    let body = Rect {
        y0: 50,
        y1: 53,
        ..BODY
    };
    let short = Marker::round(body, 1, (50, 53));
    assert_eq!((short.outer.y0, short.outer.y1), (50, 53));
    assert_eq!(short.outer_in(Phase::Dim), short.outer);
    let roomy = marker();
    assert_ne!(roomy.outer_in(Phase::Dim), roomy.outer);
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
            let dim = m.outer_in(Phase::Dim);
            assert_eq!(dim.x0 + dim.x1, body.x0 + body.x1, "k={k} {body:?}");
            assert_eq!(dim.y0 + dim.y1, body.y0 + body.y1, "k={k} {body:?}");
        }
    }
    // Twice the size at the fine zoom: bars 2 across, gaps 6 and 4 round the body.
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
    let c = painted(&small, Phase::Lit);
    let lit_across = (small.outer.x0..=small.outer.x1)
        .filter(|&x| px(&c, x, small.outer.y0) == LIT)
        .count();
    assert!(lit_across < usize::try_from(small.outer.x1 - small.outer.x0 + 1).unwrap_or(0));
}

#[test]
fn the_reserved_cells_are_the_ones_the_bars_touch() {
    let m = marker();
    let cells = m.cells((2, 4), (136, 40));
    // The top left bar spans x 36..=40 at y 57, and 37..=41 at y 58 stepped in: columns 18 to
    // 20, row 14.
    for at in [(18, 14), (20, 14)] {
        assert!(cells.contains(&at), "{at:?} in {cells:?}");
    }
    // The middle of a side and the ship itself are free, and so is the cell the old marker's
    // dark edge would have taken.
    for at in [(30, 14), (30, 20), (45, 18), (30, 17), (17, 14)] {
        assert!(!cells.contains(&at), "{at:?}");
    }
    let mut seen = cells.clone();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), cells.len(), "each cell once");
    let mut grid = TextGrid::new(136, 40);
    m.reserve(&mut grid, (2, 4));
    assert_eq!(grid.cells().len(), cells.len());
    assert!(
        grid.cells()
            .iter()
            .all(|c| c.2 == crate::ui::labels::RESERVED)
    );
}

#[test]
fn the_reserved_cells_hold_both_places_of_the_brackets_so_no_label_moves_as_they_blink() {
    let body = Rect { x0: 41, ..BODY };
    let m = Marker::round(body, 1, (4, 150));
    let cells = m.cells((2, 4), (136, 40));
    // At rest the top left bar ends at x 41 (column 20); stepped in it ends at x 42 (column 21).
    assert_eq!(m.outer.x0, 37);
    assert!(cells.contains(&(21, 14)), "{cells:?}");
    assert!(cells.contains(&(18, 14)), "{cells:?}");
    // Cells off the grid are not reserved.
    let off = m.cells((2, 4), (20, 40));
    assert!(off.iter().all(|&(c, _)| c < 20));
    assert_ne!(off.len(), 0);
}

#[test]
fn reserving_keeps_the_text_already_on_the_grid() {
    let m = marker();
    let mut grid = TextGrid::new(136, 40);
    let (col, row) = m.cells((2, 4), (136, 40))[0];
    grid.put(
        col,
        row,
        &[("x".to_string(), crate::ui::text::Tone::Bright)],
    );
    m.reserve(&mut grid, (2, 4));
    assert_eq!(grid.get(col, row).map(|c| c.0), Some('x'));
}

#[test]
fn the_rectangles_handed_out_paint_the_same_picture_as_paint() {
    let m = marker();
    for phase in [Phase::Flare, Phase::Lit, Phase::Dim] {
        let mut by_rects = Canvas::new(272, 160);
        by_rects.rect((0, 0), (271, 159), SEA, 256);
        let mut count = 0;
        m.paint_with(phase, |from, to, colour| {
            by_rects.rect(from, to, colour, 256);
            count += 1;
        });
        assert_eq!(count, 8, "{phase:?}");
        assert_eq!(by_rects, painted(&m, phase), "{phase:?}");
    }
}

#[test]
fn every_cell_a_bar_touches_shows_the_markers_own_colour_over_any_background() {
    // Snow, rock and night in no order, so that no two colours cover a cell by themselves.
    let noise = |x: i32, y: i32| {
        let light = [228, 30, 160, 66, 193, 8][usize::try_from((x * 7 + y * 13) % 6).unwrap()];
        Rgb::new(light, light, light.saturating_add(20))
    };
    // Boxes at every offset within a cell.
    for (dx, dy) in (0..2).flat_map(|dx| (0..4).map(move |dy| (dx, dy))) {
        let body = Rect {
            x0: BODY.x0 + dx,
            y0: BODY.y0 + dy,
            x1: BODY.x1 + dx,
            y1: BODY.y1 + dy,
        };
        let m = Marker::round(body, 1, (4, 150));
        for phase in [Phase::Flare, Phase::Lit, Phase::Dim] {
            let mut canvas = Canvas::new(272, 160);
            for (x, y) in (0..160).flat_map(|y| (0..272).map(move |x| (x, y))) {
                canvas.set(x, y, noise(x, y));
            }
            m.paint(&mut canvas, phase);
            let painted = canvas.clone();
            m.settle(&mut canvas, phase, (2, 4));
            let mut touched = 0;
            for (col, row) in (0..40).flat_map(|row| (0..136).map(move |col| (col, row))) {
                let at: [(i32, i32); 8] = std::array::from_fn(|i| i32::try_from(i).unwrap())
                    .map(|i| (col * 2 + i % 2, row * 4 + i / 2));
                let cell = at.map(|(x, y)| px(&canvas, x, y));
                if at
                    .iter()
                    .all(|&(x, y)| px(&painted, x, y) != phase.colour())
                {
                    let before = at.map(|(x, y)| px(&painted, x, y));
                    assert_eq!(cell, before, "{col},{row} holds no bar");
                    continue;
                }
                touched += 1;
                let (_, fg, bg) = two_colours(&cell);
                assert!(
                    fg == phase.colour() || bg == phase.colour(),
                    "{col},{row} shows {fg:?} and {bg:?} at {dx},{dy} {phase:?}"
                );
            }
            // Four corners, each over at least three cells.
            assert!(touched >= 12, "{touched}");
        }
    }
}
