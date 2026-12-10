//! Tests for where the keeper's label sits: centred across the middle of the island, on land,
//! under the tower at every window size, and inside the grid however long it is.

use super::*;
use crate::ui::text::Tone;
use crate::world::geo::LandMask;
use crate::world::pulse::lighthouse_box;
use crate::world::scene::Scene;

/// The window sizes checked: the smallest, odd ones, the two the owner looks at and larger.
const SIZES: [(u16, u16); 7] = [
    (136, 40),
    (137, 41),
    (160, 50),
    (204, 60),
    (251, 73),
    (272, 80),
    (400, 120),
];

/// "keeper working".
const LEN: u16 = 14;

#[test]
fn the_label_starts_where_it_is_centred_at_the_sizes_the_owner_looks_at() {
    let at = |cols, rows| spot(&View::sized(cols, rows), LEN, (2, 4), cols);
    assert_eq!(at(136, 40), (62, 21));
    assert_eq!(at(204, 60), (96, 31));
    assert_eq!(at(272, 80), (130, 40));
}

#[test]
fn the_label_is_centred_on_the_island_and_lies_on_it_at_every_size() {
    for (cols, rows) in SIZES {
        let pic = View::sized(cols, rows);
        let (cx, cy) = pic.to_screen(BODY.cx, BODY.cy);
        let (col, row) = spot(&pic, LEN, (2, 4), cols);
        let (left, right) = (2 * i32::from(col), 2 * i32::from(col + LEN));
        // Its middle is within one pixel of the island's.
        let middle = left + right;
        assert!((middle - (2 * cx + 1)).abs() <= 2, "{cols}x{rows}: {col}");
        assert_eq!(i32::from(row), cy / 4, "{cols}x{rows}");
        let mask = LandMask::new(&pic);
        let top = 4 * i32::from(row);
        for (x, y) in (left..right).flat_map(|x| (top..top + 4).map(move |y| (x, y))) {
            assert_eq!(
                mask.landmass(x, y),
                Some(0),
                "{cols}x{rows}: sea at {x},{y}"
            );
        }
    }
}

#[test]
fn the_label_is_under_the_tower_and_far_from_the_lamp_at_every_size() {
    for (cols, rows) in SIZES {
        let pic = View::sized(cols, rows);
        let lamp = Scene::for_view(pic).lamp();
        let (x0, _, x1, foot) = lighthouse_box(&pic, lamp);
        let (col, row) = spot(&pic, LEN, (2, 4), cols);
        let top = 4 * i32::from(row);
        assert!(top > foot, "{cols}x{rows}: row {row}, foot {foot}");
        assert!(top > lamp.1 + 8, "{cols}x{rows}: row {row}, lamp {lamp:?}");
        // And straight under it: the tower's middle is over the words.
        let (left, right) = (2 * i32::from(col), 2 * i32::from(col + LEN));
        assert!(left < x0 && x1 < right, "{cols}x{rows}: {left}..{right}");
    }
}

#[test]
fn a_long_label_stays_centred_and_one_too_long_starts_at_the_left_edge() {
    let pic = View::sized(136, 40);
    let at = |len| spot(&pic, len, (2, 4), 136).0;
    // 137.5 is the island's middle: 60 cells from 39 end at 99, around 138.
    assert_eq!(at(60), 39);
    assert_eq!(at(134), 2);
    assert_eq!(at(135), 1);
    // Room for one more cell only on the left: the right edge holds it in.
    assert_eq!(at(136), 0);
    assert_eq!(at(200), 0);
    assert_eq!(at(0), 69);
}

#[test]
fn a_label_off_the_right_is_moved_in_only_as_far_as_the_edge() {
    let pic = View::sized(136, 40);
    // In a grid narrower than the picture the island's middle is near the right edge.
    assert_eq!(spot(&pic, 20, (2, 4), 70), (50, 21));
    assert_eq!(spot(&pic, 20, (2, 4), 78), (58, 21));
    assert_eq!(spot(&pic, 20, (2, 4), 79), (59, 21));
    assert_eq!(spot(&pic, 20, (2, 4), 100), (59, 21));
}

#[test]
fn the_label_is_placed_at_its_cell_size_in_a_fine_picture() {
    let pic = View::new(2);
    let (cx, cy) = pic.to_screen(BODY.cx, BODY.cy);
    let (col, row) = spot(&pic, LEN, (4, 8), 136);
    assert_eq!(i32::from(row), cy / 8);
    let middle = 4 * i32::from(col) * 2 + 4 * i32::from(LEN);
    assert!((middle - (2 * cx + 1)).abs() <= 4, "{col} {cx}");
}

#[test]
fn put_writes_the_label_at_its_spot_and_counts_wide_chars_twice() {
    let pic = View::sized(136, 40);
    let mut grid = TextGrid::new(136, 40);
    let label = vec![
        ("keeper".to_owned(), Tone::Bright),
        (" 漢".to_owned(), Tone::Text),
    ];
    let (col, row, len) = put(&mut grid, &pic, &label, 9, (2, 4), &[]);
    assert_eq!(len, 9);
    assert_eq!((col, row), spot(&pic, 9, (2, 4), 136));
    assert_eq!(grid.get(col, row), Some(('k', Tone::Bright)));
    assert_eq!(grid.get(col + 7, row), Some(('漢', Tone::Text)));
    assert_eq!(grid.get(col + 9, row), None);
    assert_eq!(grid.get(col - 1, row), None);
}

#[test]
fn put_places_by_the_room_and_returns_the_width_of_the_words() {
    let pic = View::sized(136, 40);
    let label = vec![("keeper".to_owned(), Tone::Text)];
    let (col, row) = spot(&pic, LEN, (2, 4), 136);
    // A cell past the words but inside the room still moves it down.
    let clear = [(col + LEN - 1, row)];
    let mut grid = TextGrid::new(136, 40);
    let at = put(&mut grid, &pic, &label, usize::from(LEN), (2, 4), &clear);
    assert_eq!(at, (col, row + 1, 6));
    assert_eq!(grid.get(col, row + 1), Some(('k', Tone::Text)));
}

#[test]
fn put_moves_the_label_down_only_as_far_as_its_cells_touch_none_to_keep_clear() {
    let pic = View::sized(136, 40);
    let label = vec![("keeper working".to_owned(), Tone::Text)];
    let (col, row) = spot(&pic, LEN, (2, 4), 136);
    let at = |clear: &[(u16, u16)]| {
        let mut grid = TextGrid::new(136, 40);
        let (c, r, _) = put(&mut grid, &pic, &label, usize::from(LEN), (2, 4), clear);
        assert_eq!(grid.get(c, r), Some(('k', Tone::Text)));
        (c, r)
    };
    // Cells just off either end of the label, or on other rows, leave it where it is.
    let beside = [(col - 1, row), (col + LEN, row), (col, row + 2)];
    assert_eq!(at(&beside), (col, row));
    // Its first and last cells each move it, and a second row taken moves it two.
    assert_eq!(at(&[(col, row)]), (col, row + 1));
    assert_eq!(at(&[(col + LEN - 1, row)]), (col, row + 1));
    assert_eq!(at(&[(col + 3, row), (col + 5, row + 1)]), (col, row + 2));
}
