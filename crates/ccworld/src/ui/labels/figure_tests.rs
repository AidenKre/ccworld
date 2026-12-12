//! Tests that a figure on a second line never cuts the name of a ship that states something.

use super::*;

/// The anchor of a label in a slot of `px` pixels that starts at pixel `left`, under pixel row
/// `foot`.
fn slot(left: i32, foot: i32, px: i32) -> LabelAnchor {
    LabelAnchor {
        left,
        below: foot,
        room: Some(px),
    }
}

fn named(name: &str, figure: &str, tone: Tone) -> Vec<Seg> {
    vec![(name.to_string(), Tone::Bright), (figure.to_string(), tone)]
}

fn text_at(g: &TextGrid, col: u16, row: u16, len: u16) -> String {
    (col..col + len)
        .map(|c| g.get(c, row).map_or('.', |(ch, _)| ch))
        .collect()
}

/// A busy ship whose figure goes on a second line, left of a ship whose name lies on that row.
fn crossing(state: Vec<Seg>, top: Option<usize>) -> TextGrid {
    let busy = named("harbour", " 840/min", Tone::Text);
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    // Cells of 2 x 4 pixels: the busy label is at column 21, rows 21 and 22; the other's name at
    // column 25 on row 22, so the busy figure would lie over its first three cells.
    let anchors = [slot(42, 80, 24), slot(50, 84, 24)];
    place_labels(&mut g, &anchors, &[busy, state], (2, 4), top);
    g
}

#[test]
fn a_figure_stops_short_of_the_name_of_a_ship_that_needs_a_person() {
    for top in [None, Some(0), Some(1)] {
        let g = crossing(named("lantern", " plan 1s", Tone::Alert), top);
        assert_eq!(text_at(&g, 21, 22, 11), "840…lantern", "{top:?}");
        assert_eq!(text_at(&g, 25, 23, 7), "plan 1s", "{top:?}");
    }
}

#[test]
fn a_figure_stops_short_of_the_name_of_a_ship_at_its_limit() {
    let g = crossing(named("lantern", " limit", Tone::Quiet), None);
    assert_eq!(text_at(&g, 21, 22, 11), "840…lantern");
}

#[test]
fn a_figure_is_drawn_whole_over_the_name_of_a_ship_that_states_nothing() {
    let g = crossing(vec![("lantern".to_string(), Tone::Quiet)], None);
    assert_eq!(text_at(&g, 21, 22, 11), "840/mintern");
}

#[test]
fn a_figure_that_starts_on_a_name_that_states_something_is_not_drawn() {
    let busy = named("harbourx", " 840/min", Tone::Text);
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let waiting = named("lantern", " plan 1s", Tone::Alert);
    // The name of the waiting ship starts on the busy figure's first cell.
    let anchors = [slot(42, 80, 24), slot(42, 84, 24)];
    place_labels(&mut g, &anchors, &[busy, waiting], (2, 4), None);
    assert_eq!(text_at(&g, 21, 22, 7), "lantern");
}

/// A ship that states nothing, its name on row 22 from column 25 to 31, and a ship whose state
/// `word` lies on row 22 from column `col`.
fn beside(word: Vec<Seg>, col: i32) -> TextGrid {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let still = vec![("lantern".to_string(), Tone::Quiet)];
    let anchors = [slot(50, 84, 24), slot(2 * col, 80, 24)];
    place_labels(&mut g, &anchors, &[still, word], (2, 4), None);
    g
}

#[test]
fn a_state_one_cell_after_a_name_cuts_the_name_short() {
    let g = beside(named("harbour", " limit", Tone::Quiet), 33);
    assert_eq!(text_at(&g, 25, 22, 10), "lanter….li");
}

#[test]
fn a_state_two_cells_after_a_name_leaves_the_name_whole() {
    let g = beside(named("harbour", " limit", Tone::Quiet), 34);
    assert_eq!(text_at(&g, 25, 22, 10), "lantern..l");
}

#[test]
fn a_figure_one_cell_after_a_name_leaves_the_name_whole() {
    let g = beside(named("harbour", " 840/min", Tone::Text), 33);
    assert_eq!(text_at(&g, 25, 22, 10), "lantern.84");
}
