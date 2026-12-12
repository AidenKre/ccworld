//! Tests of the grid's reserved cells and of reading and overwriting single cells.

use super::*;

fn seg(s: &str) -> Vec<Seg> {
    vec![(s.to_string(), Tone::Bright)]
}

fn text_at(g: &TextGrid, col: u16, row: u16, len: u16) -> String {
    (col..col + len)
        .map(|c| g.get(c, row).map_or('.', |(ch, _)| ch))
        .collect()
}

#[test]
fn a_reserved_cell_draws_nothing_and_is_never_written_over() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.reserve(19, 10);
    assert_eq!(g.get(19, 10), Some((RESERVED, Tone::Dim)));
    // A label running through it keeps its letters either side and leaves the cell as it was.
    g.put(18, 10, &seg("abc"));
    assert_eq!(text_at(&g, 18, 10, 3), "a\u{1}c");
    assert_eq!(g.cells().len(), 3);
    assert_eq!(g.cells().iter().filter(|c| c.2 == RESERVED).count(), 1);
}

#[test]
fn reserving_a_cell_that_holds_text_leaves_the_text() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.put(5, 3, &seg("hi"));
    g.reserve(5, 3);
    g.reserve(MIN_COLS, 3);
    g.reserve(0, MIN_ROWS);
    assert_eq!(text_at(&g, 5, 3, 2), "hi");
    assert_eq!(g.cells().len(), 2);
    assert_eq!(g.get(MIN_COLS, 3), None);
}

#[test]
fn a_wide_char_beside_a_reserved_cell_is_not_split() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.reserve(11, 4);
    let end = g.put(10, 4, &[("\u{4e2d}".to_string(), Tone::Bright)]);
    assert_eq!(end, 11);
    assert_eq!(g.get(10, 4), Some((' ', Tone::Bright)));
    assert_eq!(g.get(11, 4), Some((RESERVED, Tone::Dim)));
    assert_eq!(g.cells().len(), 2);
}

#[test]
fn get_past_the_last_column_does_not_read_the_next_row() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.put(0, 1, &seg("x"));
    assert_eq!(g.get(0, 1), Some(('x', Tone::Bright)));
    assert_eq!(g.get(MIN_COLS, 0), None);
    assert_eq!(g.get(0, MIN_ROWS), None);
}

#[test]
fn overwriting_a_narrow_char_leaves_the_next_cell_untouched() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.put(4, 1, &seg("ab"));
    g.put(4, 1, &seg("x"));
    assert_eq!(g.get(4, 1), Some(('x', Tone::Bright)));
    assert_eq!(g.get(5, 1), Some(('b', Tone::Bright)));
}
