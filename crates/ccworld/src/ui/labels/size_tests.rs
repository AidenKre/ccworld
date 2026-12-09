//! Tests that label placement follows the size of the grid, on a grid wider and taller than the
//! smallest window.

use super::*;

const COLS_204: u16 = 204;
const ROWS_60: u16 = 60;
/// A cell of 2 x 4 pixels, as at pixel multiplier 1.
const CELL: (i32, i32) = (2, 4);

fn seg(s: &str) -> Vec<Seg> {
    vec![(s.to_string(), Tone::Bright)]
}

fn boxed(x0: i32, waterline: i32) -> LabelBox {
    LabelBox {
        x0,
        top: waterline - 40,
        x1: x0 + 20,
        waterline,
        above: false,
    }
}

fn text_at(g: &TextGrid, col: u16, row: u16, len: u16) -> String {
    (col..col + len)
        .map(|c| g.get(c, row).map_or('.', |(ch, _)| ch))
        .collect()
}

#[test]
fn a_label_at_the_right_edge_of_a_wide_grid_ends_inside_it() {
    let mut g = TextGrid::new(COLS_204, ROWS_60);
    // The box starts at column 202, so the label would run off the grid where it is wished.
    let at = place_labels(&mut g, &[boxed(404, 80)], &[seg("0123456789")], CELL, None);
    assert_eq!(at, [Some((193, 21))]);
    assert_eq!(text_at(&g, 193, 21, 10), "0123456789");
    assert_eq!(g.get(203, 21), None);
}

#[test]
fn a_label_past_column_136_stays_where_it_is_wished() {
    let mut g = TextGrid::new(COLS_204, ROWS_60);
    let at = place_labels(&mut g, &[boxed(380, 80)], &[seg("0123456789")], CELL, None);
    assert_eq!(at, [Some((191, 21))]);
}

#[test]
fn corners_of_a_box_at_the_right_edge_stop_at_column_202() {
    let mut g = TextGrid::new(COLS_204, ROWS_60);
    let b = LabelBox {
        x0: 380,
        top: 40,
        x1: 406,
        waterline: 80,
        above: false,
    };
    corners(&mut g, &b, CELL);
    assert_eq!(text_at(&g, 202, 10, 2), "─┐");
    assert_eq!(text_at(&g, 202, 20, 2), "─┘");
    assert_eq!(g.get(201, 10), None);
    assert_eq!(g.cells().len(), 8);
    assert!(g.cells().iter().all(|&(col, _, _, _)| col < COLS_204));
}

#[test]
fn a_label_near_the_bottom_may_use_row_56_and_never_row_57() {
    let mut g = TextGrid::new(COLS_204, ROWS_60);
    // The waterline is at row 56, so a label below it would like row 57.
    let boxes = [boxed(100, 224), boxed(100, 224), boxed(100, 224)];
    let labels = [seg("one"), seg("two"), seg("three")];
    let at = place_labels(&mut g, &boxes, &labels, CELL, None);
    assert_eq!(at[0], Some((51, 56)));
    assert!(at.iter().flatten().all(|&(_, row)| row <= 56), "{at:?}");
    assert_eq!(g.cells().iter().filter(|c| c.1 >= 57).count(), 0);
}

#[test]
fn labels_from_the_middle_of_a_wide_grid_go_first() {
    let mut g = TextGrid::new(COLS_204, ROWS_60);
    let long = |name: &str| vec![(name.repeat(45), Tone::Alert)];
    // The boxes' labels would cross: the one nearer the middle of 204 columns (column 102)
    // is placed first and gets the column it wishes; with 136 columns the other would be.
    let boxes = [boxed(130, 80), boxed(200, 80)];
    let at = place_labels(&mut g, &boxes, &[long("a"), long("b")], CELL, None);
    assert_eq!(at[1], Some((101, 21)));
    assert_ne!(at[0], Some((66, 21)));
}

#[test]
fn a_grid_too_short_for_the_panel_still_puts_a_label_on_row_one() {
    let mut g = TextGrid::new(40, 3);
    let at = place_labels(&mut g, &[boxed(20, 8)], &[seg("one")], CELL, None);
    assert_eq!(at, [Some((11, 1))]);
    assert_eq!(text_at(&g, 11, 1, 3), "one");
}
