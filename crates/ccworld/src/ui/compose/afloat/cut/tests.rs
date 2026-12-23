use std::sync::Arc;

use ccworld_term::Picture;

use super::*;
use crate::world::fleet_draw::HULL;

/// A piece of `size` picture pixels with its top left at `at`.
fn piece(at: (i32, i32), size: (u16, u16)) -> Piece {
    Piece {
        key: (7, HULL),
        at,
        picture: Arc::new(Picture {
            width: size.0,
            height: size.1,
            rgba: vec![9; usize::from(size.0) * usize::from(size.1) * 4],
        }),
        order: 4,
        foot: at.1,
    }
}

/// Whether the cell `(x, y)` is in `area`.
fn holds(area: Area, (x, y): (i32, i32)) -> bool {
    (area.0..=area.2).contains(&x) && (area.1..=area.3).contains(&y)
}

#[test]
fn two_rectangles_share_the_cells_both_hold() {
    assert_eq!(common((0, 0, 5, 5), (3, 4, 9, 9)), Some((3, 4, 5, 5)));
    assert_eq!(common((3, 4, 9, 9), (0, 0, 5, 5)), Some((3, 4, 5, 5)));
    assert_eq!(common((0, 0, 5, 5), (5, 5, 5, 5)), Some((5, 5, 5, 5)));
    assert_eq!(common((0, 0, 5, 5), (6, 0, 9, 5)), None);
    assert_eq!(common((0, 0, 5, 5), (0, 6, 5, 9)), None);
    assert_eq!(common((6, 0, 9, 5), (0, 0, 5, 5)), None);
    assert_eq!(common((0, 6, 5, 9), (0, 0, 5, 5)), None);
}

#[test]
fn a_hole_in_the_middle_leaves_the_rows_above_and_below_whole_and_a_part_on_each_side() {
    let mut free = vec![(10, 4, 15, 7)];
    take(&mut free, (12, 5, 13, 5));
    assert_eq!(
        free,
        [
            (10, 4, 15, 4),
            (10, 6, 15, 7),
            (10, 5, 11, 5),
            (14, 5, 15, 5)
        ]
    );
}

#[test]
fn a_line_of_chars_leaves_no_more_parts_than_one_hole_as_wide() {
    let mut by_char = vec![(10, 4, 15, 7)];
    for col in 8..=20 {
        take(&mut by_char, (col, 5, col, 5));
    }
    assert_eq!(by_char, [(10, 4, 15, 4), (10, 6, 15, 7)]);
    let mut part = vec![(10, 4, 15, 7)];
    for col in 12..=13 {
        take(&mut part, (col, 5, col, 5));
    }
    assert_eq!(
        part,
        [
            (10, 4, 15, 4),
            (10, 6, 15, 7),
            (10, 5, 11, 5),
            (14, 5, 15, 5)
        ]
    );
}

#[test]
fn a_hole_at_an_edge_leaves_nothing_past_that_edge() {
    let whole = (10, 4, 15, 7);
    let left = |hole| {
        let mut free = vec![whole];
        take(&mut free, hole);
        free
    };
    assert_eq!(left((0, 0, 30, 30)), []);
    assert_eq!(left(whole), []);
    assert_eq!(left((16, 4, 20, 7)), [whole], "beside it");
    assert_eq!(left((10, 8, 15, 9)), [whole], "under it");
    assert_eq!(left((0, 0, 12, 5)), [(10, 6, 15, 7), (13, 4, 15, 5)]);
    assert_eq!(left((13, 6, 30, 30)), [(10, 4, 15, 5), (10, 6, 12, 7)]);
    assert_eq!(left((10, 4, 15, 4)), [(10, 5, 15, 7)]);
    assert_eq!(left((10, 7, 15, 7)), [(10, 4, 15, 6)]);
    assert_eq!(left((10, 4, 10, 7)), [(11, 4, 15, 7)]);
    assert_eq!(left((15, 4, 15, 7)), [(10, 4, 14, 7)]);
}

#[test]
fn what_is_left_is_every_cell_outside_the_holes_once() {
    let whole = (2, 1, 13, 9);
    let holes = [
        (4, 3, 6, 3),
        (5, 2, 5, 6),
        (0, 8, 3, 12),
        (9, 0, 20, 2),
        (11, 5, 11, 5),
        (7, 7, 9, 8),
        (5, 3, 5, 3),
    ];
    let mut free = vec![whole];
    for (n, &hole) in holes.iter().enumerate() {
        take(&mut free, hole);
        for x in 0..16 {
            for y in 0..12 {
                let taken = holes[..=n].iter().any(|&h| holds(h, (x, y)));
                let want = usize::from(holds(whole, (x, y)) && !taken);
                let got = free.iter().filter(|&&a| holds(a, (x, y))).count();
                assert_eq!(got, want, "hole {n}, cell {x} {y}");
            }
        }
    }
    assert!(free.iter().all(|a| a.0 <= a.2 && a.1 <= a.3), "{free:?}");
}

#[test]
fn a_part_touches_the_cells_its_pixels_lie_in() {
    // Two picture pixels across a cell and four down.
    let part = Part::whole(&piece((20, 16), (12, 16)), (2, 4));
    assert_eq!(part.touched, (10, 4, 15, 7));
    assert_eq!(part.free, None);
    assert_eq!(part.piece, piece((20, 16), (12, 16)));
    let odd = Part::whole(&piece((21, 17), (12, 16)), (2, 4));
    assert_eq!(odd.touched, (10, 4, 16, 8));
    let one = Part::whole(&piece((21, 19), (1, 1)), (2, 4));
    assert_eq!(one.touched, (10, 4, 10, 4));
    let before = Part::whole(&piece((-3, -5), (4, 6)), (2, 4));
    assert_eq!(before.touched, (-2, -2, 0, 0));
}

#[test]
fn a_part_kept_to_a_window_is_whole_inside_it_and_cut_at_its_edge() {
    let part = |window| {
        let mut part = Part::whole(&piece((20, 16), (12, 16)), (2, 4));
        part.keep_to(window);
        part.free
    };
    assert_eq!(part((0, 0, 135, 39)), None);
    assert_eq!(part((10, 4, 15, 7)), None);
    assert_eq!(part((0, 5, 135, 39)), Some(vec![(10, 5, 15, 7)]));
    assert_eq!(part((0, 0, 12, 39)), Some(vec![(10, 4, 12, 7)]));
    assert_eq!(part((0, 8, 135, 39)), Some(vec![]));
}

#[test]
fn a_part_loses_the_cells_of_a_hole_that_reaches_it_only() {
    let mut part = Part::whole(&piece((20, 16), (12, 16)), (2, 4));
    part.lose((16, 0, 20, 39));
    part.lose((0, 8, 135, 8));
    assert_eq!(part.free, None, "nothing reached it");
    part.lose((15, 7, 15, 7));
    assert_eq!(part.free, Some(vec![(10, 4, 15, 6), (10, 7, 14, 7)]));
    part.lose((0, 0, 135, 39));
    assert_eq!(part.free, Some(vec![]));
    // A part already cut at the window's edge loses from what it has left.
    let mut cut = Part::whole(&piece((20, 16), (12, 16)), (2, 4));
    cut.keep_to((0, 6, 135, 39));
    cut.lose((10, 4, 15, 6));
    assert_eq!(cut.free, Some(vec![(10, 7, 15, 7)]));
}
