//! Tests of the cells a label can touch and of blanking a rectangle of a grid.

use super::*;
use crate::ui::text::Tone;

fn words(parts: &[&str]) -> Vec<Seg> {
    parts
        .iter()
        .map(|p| ((*p).to_string(), Tone::Text))
        .collect()
}

fn spot(room: usize, col: u16, row: u16) -> LabelSpot {
    LabelSpot {
        room,
        free: room,
        col,
        row,
        moving: false,
    }
}

#[test]
fn a_label_that_fits_the_slot_is_one_line_of_its_own_width() {
    let at = spot(9, 58, 28);
    assert_eq!(at.touched(&words(&["ab", " 1k"])), (56..63, 28..29));
    assert_eq!(at.touched(&words(&["abcdefghi"])), (56..67, 28..29));
    assert_eq!(at.touched(&[]), (56..58, 28..29));
}

#[test]
fn a_label_that_does_not_fit_has_its_name_cut_to_the_slot_and_the_figure_on_a_second_line() {
    let at = spot(9, 58, 28);
    // The figure's leading space is not drawn on the second line.
    assert_eq!(at.touched(&words(&["proj0", " done 5s"])), (56..65, 28..30));
    assert_eq!(
        at.touched(&words(&["abcdefghijkl", " 1k"])),
        (56..67, 28..30)
    );
    // The second line is cut to the wider of the slot and `FREE_CELLS`.
    let long = "x".repeat(40);
    assert_eq!(at.touched(&words(&["ab", &long])), (56..76, 28..30));
    assert_eq!(
        spot(30, 58, 28).touched(&words(&["ab", &long])),
        (56..88, 28..30)
    );
}

#[test]
fn a_name_that_runs_past_the_slot_touches_the_cells_it_runs_to() {
    let at = LabelSpot {
        free: 30,
        ..spot(9, 58, 28)
    };
    let name = "n".repeat(20);
    assert_eq!(at.touched(&words(&[&name, " 1k"])), (56..78, 28..30));
}

#[test]
fn a_label_at_the_edge_of_the_grid_does_not_wrap_round() {
    assert_eq!(spot(9, 1, 0).touched(&words(&["ab"])), (0..3, 0..1));
    let last = spot(9, u16::MAX - 1, u16::MAX);
    let (cols, rows) = last.touched(&words(&["proj0", " done 5s"]));
    assert_eq!((cols.end, rows.end), (u16::MAX, u16::MAX));
}

#[test]
fn blanking_a_rectangle_leaves_the_rest_and_the_occupancy_as_a_grid_that_never_held_it() {
    let mut grid = TextGrid::new(10, 4);
    grid.put(2, 1, &words(&["hello"]));
    grid.put(0, 2, &words(&["world"]));
    grid.blank(&(1..4), &(1..2));
    let mut expected = TextGrid::new(10, 4);
    expected.put(4, 1, &words(&["llo"]));
    expected.put(0, 2, &words(&["world"]));
    assert_eq!(grid, expected);
    assert_eq!(grid.cells().len(), 8);
}

#[test]
fn blanking_past_the_edge_of_the_grid_blanks_the_cells_inside() {
    let mut grid = TextGrid::new(10, 4);
    grid.put(6, 3, &words(&["abcd"]));
    grid.put(0, 0, &words(&["top"]));
    grid.blank(&(8..500), &(2..500));
    let mut expected = TextGrid::new(10, 4);
    expected.put(6, 3, &words(&["ab"]));
    expected.put(0, 0, &words(&["top"]));
    assert_eq!(grid, expected);
}
