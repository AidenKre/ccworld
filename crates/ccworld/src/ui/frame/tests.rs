//! Tests of the selection frame: where the ring lies, its pulse, and the pixels it paints.

use super::*;

fn reach(x0: i32, y0: i32, x1: i32, y1: i32) -> Rect {
    Rect { x0, y0, x1, y1 }
}

#[test]
fn the_ring_lies_one_cell_outside_the_box() {
    let ring = Ring::round(reach(40, 40, 100, 80), (2, 4), (1, 36));
    assert_eq!(
        (ring.col0, ring.row0, ring.col1, ring.row1),
        (19, 9, 51, 21)
    );
    // 33 columns and 13 rows: the two long sides and the cells between on the short ones.
    assert_eq!(ring.cells().len(), 2 * 33 + 2 * 11);
    assert!(ring.cells().contains(&(19, 9)) && ring.cells().contains(&(51, 21)));
    assert!(!ring.cells().contains(&(20, 10)));
}

#[test]
fn a_box_past_the_picture_is_held_on_its_edges_and_the_limits() {
    let ring = Ring::round(reach(-20, -20, 1000, 4000), (2, 4), (3, 36));
    assert_eq!(
        (ring.col0, ring.row0, ring.col1, ring.row1),
        (0, 3, 135, 36)
    );
    let extreme = Ring::round(
        reach(i32::MIN, i32::MIN, i32::MAX, i32::MAX),
        (1, 1),
        (1, 36),
    );
    assert_eq!(
        (extreme.col0, extreme.row0, extreme.col1, extreme.row1),
        (0, 1, 135, 36)
    );
}

#[test]
fn a_one_cell_ring_lists_its_cell_once() {
    let ring = Ring::round(reach(10, 10, 10, 10), (40, 40), (0, 36));
    assert_eq!((ring.col0, ring.row0, ring.col1, ring.row1), (0, 0, 1, 1));
    assert_eq!(ring.cells().len(), 4);
    let flat = Ring {
        col0: 5,
        row0: 5,
        col1: 5,
        row1: 5,
    };
    assert_eq!(flat.cells(), vec![(5, 5)]);
}

#[test]
fn the_line_pulses_through_its_levels_one_step_at_a_time() {
    let at = |t: u64| LEVELS.iter().position(|c| *c == line_colour(t));
    let want = [0, 1, 2, 3, 2, 1, 0, 1];
    for (step, level) in want.iter().enumerate() {
        let t = step as u64 * STEP_MS;
        assert_eq!(at(t), Some(*level), "step {step}");
        assert_eq!(
            at(t + STEP_MS - 1),
            Some(*level),
            "held to the end of step {step}"
        );
    }
}

#[test]
fn the_frame_paints_a_line_on_a_dark_edge_and_touches_nothing_else() {
    let white = Rgb::new(250, 250, 250);
    let mut c = Canvas::new(40, 60);
    c.rect((0, 0), (39, 59), white, 256);
    let ring = Ring {
        col0: 1,
        row0: 1,
        col1: 3,
        row1: 3,
    };
    let line = LEVELS[3];
    ring.paint(&mut c, (2, 4), 1, line);
    let at = |x, y| c.get(x, y);
    // The line: one pixel along the inner terminal cell of each side.
    for (x, y) in [(4, 5), (4, 14), (2, 10), (7, 10), (2, 5), (7, 14)] {
        assert_eq!(at(x, y), Some(line), "{x},{y}");
    }
    // The rest of the ring is darkened, not painted over.
    for (x, y) in [(4, 6), (4, 4), (3, 10), (4, 15), (3, 8)] {
        let p = at(x, y).unwrap_or(white);
        assert!(p != line && p != white && p.r < 100, "{x},{y}: {p:?}");
    }
    // Inside the ring and outside it: untouched.
    for (x, y) in [(4, 10), (5, 9), (0, 0), (8, 10), (4, 16), (1, 10)] {
        assert_eq!(at(x, y), Some(white), "{x},{y}");
    }
}

#[test]
fn the_line_is_as_thick_as_the_zoom() {
    let mut c = Canvas::new(80, 120);
    let ring = Ring {
        col0: 1,
        row0: 1,
        col1: 3,
        row1: 3,
    };
    ring.paint(&mut c, (4, 8), 2, LEVELS[0]);
    let (x0, y0) = (4 + 4 - 2, 8 + 8 - 4);
    for (x, y) in [
        (x0 + 3, y0 + 1),
        (x0 + 3, y0 + 2),
        (x0, y0 + 5),
        (x0 + 1, y0 + 5),
    ] {
        assert_eq!(c.get(x, y), Some(LEVELS[0]), "{x},{y}");
    }
    assert_ne!(c.get(x0 + 3, y0 + 3), Some(LEVELS[0]));
    assert_ne!(c.get(x0 + 2, y0 + 5), Some(LEVELS[0]));
}
