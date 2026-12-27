//! Tests that a name runs into the free cells right of its slot, and stops one empty cell before
//! the next label, at the grid's edge or before a reserved cell.

use super::*;

/// Forty cells, the longest name.
const LONG: &str = "abcdefghij0123456789ABCDEFGHIJklmnopqrst";

/// The first `cells` cells of [`LONG`].
fn long(cells: usize) -> String {
    LONG.chars().take(cells).collect()
}

fn named(name: &str, figure: &str, tone: Tone) -> Vec<Seg> {
    let mut segs = vec![(name.to_string(), Tone::Bright)];
    if !figure.is_empty() {
        segs.push((format!(" {figure}"), tone));
    }
    segs
}

fn name(s: &str) -> Vec<Seg> {
    named(s, "", Tone::Text)
}

/// The anchor of a label that starts in the cell pixel `left` is in, under pixel row `foot`, in
/// a slot of no berth.
fn below(left: i32, foot: i32) -> LabelAnchor {
    LabelAnchor {
        left,
        below: foot,
        room: None,
    }
}

fn text_at(g: &TextGrid, col: u16, row: u16, len: u16) -> String {
    (col..col + len)
        .map(|c| g.get(c, row).map_or('.', |(ch, _)| ch))
        .collect()
}

/// The grid the labels make, with cells of 2 x 4 pixels.
fn placed(anchors: &[LabelAnchor], labels: &[Vec<Seg>], top: Option<usize>) -> TextGrid {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    place_labels(&mut g, anchors, labels, (2, 4), top);
    g
}

#[test]
fn a_ship_alone_at_sea_has_its_name_of_40_cells_whole() {
    let g = placed(&[below(42, 80)], &[name(LONG)], None);
    assert_eq!(text_at(&g, 21, 21, 41), format!("{LONG}."));
}

#[test]
fn a_name_is_cut_one_empty_cell_before_the_next_label() {
    let anchors = [below(42, 80), below(102, 80)];
    for top in [None, Some(0), Some(1)] {
        let g = placed(&anchors, &[name(LONG), name("next")], top);
        let want = format!("{}….next", long(28));
        assert_eq!(text_at(&g, 21, 21, 34), want, "{top:?}");
    }
}

#[test]
fn a_name_stops_before_the_second_line_of_another_label_on_its_row() {
    // The other label's first line is on row 20 and its figure on row 21, from column 51.
    let anchors = [below(42, 80), below(102, 76)];
    let other = named("seventeen-cell-nm", "840/min", Tone::Text);
    let g = placed(&anchors, &[name(LONG), other], None);
    let want = format!("{}….840/min", long(28));
    assert_eq!(text_at(&g, 21, 21, 37), want);
}

#[test]
fn a_name_at_the_right_edge_of_the_grid_runs_to_the_last_column() {
    let g = placed(&[below(1002, 40)], &[name(LONG)], None);
    assert_eq!(text_at(&g, 117, 11, 19), format!("{}…", long(18)));
}

#[test]
fn a_blocked_neighbour_keeps_its_words() {
    let anchors = [below(42, 80), below(94, 80)];
    let blocked = named("web", "permission 2m", Tone::Alert);
    let g = placed(&anchors, &[name(LONG), blocked], None);
    let want = format!("{}….web permission 2m", long(24));
    assert_eq!(text_at(&g, 21, 21, 43), want);
}

#[test]
fn a_name_does_not_cover_the_words_of_a_label_that_starts_left_of_it() {
    // The left label reaches column 27, past the right one's slot of 9 cells from column 14.
    let slot = LabelAnchor {
        room: Some(21),
        ..below(28, 80)
    };
    let left = named("abcdefghij", "limit!!", Tone::Alert);
    let g = placed(&[below(20, 80), slot], &[left, name(&long(30))], None);
    assert_eq!(text_at(&g, 10, 21, 18), "abcdabcdefgh…mit!!");
    assert_eq!(text_at(&g, 28, 21, 2), "..");
}

#[test]
fn a_wide_name_is_cut_at_the_free_cells_without_splitting_a_char() {
    // 29 cells are free before the gap: 14 wide chars and the `…`.
    let g = placed(
        &[below(42, 80), below(102, 80)],
        &[name(&"漢".repeat(20)), name("next")],
        None,
    );
    assert_eq!(g.get(47, 21).map(|c| c.0), Some('漢'));
    assert_eq!(g.get(49, 21).map(|c| c.0), Some('…'));
    assert_eq!(g.get(50, 21), None);
    assert_eq!(text_at(&g, 51, 21, 4), "next");
}

#[test]
fn a_name_stops_before_a_reserved_cell() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.reserve(50, 21);
    place_labels(&mut g, &[below(42, 80)], &[name(LONG)], (2, 4), None);
    assert_eq!(text_at(&g, 21, 21, 29), format!("{}…", long(28)));
    assert_eq!(g.get(50, 21).map(|c| c.0), Some(RESERVED));
    assert_eq!(g.get(51, 21), None);
}

#[test]
fn a_name_that_fits_the_free_cells_but_not_the_slot_keeps_its_figure_below() {
    let g = placed(
        &[below(42, 80)],
        &[named(LONG, "840/min", Tone::Text)],
        None,
    );
    assert_eq!(text_at(&g, 21, 21, 41), format!("{LONG}."));
    assert_eq!(text_at(&g, 21, 22, 8), "840/min.");
}

/// What [`widen()`] gives the label at column 20, row 5, in a slot of 9 cells with a name of 30,
/// beside the label `other` at (`col`, `row`).
fn room_beside(other: Vec<Seg>, col: u16, row: u16) -> usize {
    let at = |col, row| LabelSpot {
        room: 9,
        free: 9,
        col,
        row,
        moving: false,
    };
    let mut spots = [at(20, 5), at(col, row)];
    widen(&mut spots, &[name(&long(30)), other], 136, &[], None);
    spots[0].free
}

#[test]
fn only_a_line_on_its_row_limits_a_name() {
    let tall = || named("web", "permission 2m", Tone::Alert);
    assert_eq!(room_beside(tall(), 35, 5), 14);
    assert_eq!(room_beside(tall(), 35, 4), 14, "its second line");
    assert_eq!(room_beside(tall(), 35, 6), 116);
    assert_eq!(room_beside(tall(), 35, 3), 116);
    // A name alone has no second line, however long.
    assert_eq!(room_beside(name(&long(30)), 35, 4), 116);
}

#[test]
fn a_line_that_starts_left_stops_a_name_only_when_it_passes_the_slot() {
    // From column 20 the slot ends before column 29.
    assert_eq!(room_beside(name("123456789"), 20, 5), 116);
    assert_eq!(room_beside(name("12345678"), 21, 5), 9);
    let wide = |col| {
        let at = |col, room| LabelSpot {
            room,
            free: room,
            col,
            row: 5,
            moving: false,
        };
        let mut spots = [at(20, 9), at(col, 18)];
        let labels = [name(&long(30)), name(&long(10))];
        widen(&mut spots, &labels, 136, &[], None);
        spots[0].free
    };
    assert_eq!(wide(19), 116, "it ends where the slot does");
    assert_eq!(wide(20), 9, "it ends a cell past the slot");
}

#[test]
fn kept_free_cells_and_the_other_line_limit_a_name_from_the_end_of_its_slot() {
    let room = |reserved: &[(u16, u16)], other| {
        let mut spots = [LabelSpot {
            room: 9,
            free: 9,
            col: 20,
            row: 5,
            moving: false,
        }];
        widen(&mut spots, &[name(&long(30))], 136, reserved, other);
        spots[0].free
    };
    assert_eq!(room(&[], None), 116);
    assert_eq!(room(&[(29, 5)], None), 9);
    assert_eq!(room(&[(40, 5)], None), 20);
    assert_eq!(room(&[(28, 5), (40, 6)], None), 116);
    assert_eq!(room(&[], Some((40, 5, 14))), 19);
    assert_eq!(room(&[], Some((40, 6, 14))), 116);
}

#[test]
fn a_name_that_fits_its_slot_is_given_no_more() {
    let mut spots = [LabelSpot {
        room: 9,
        free: 9,
        col: 20,
        row: 5,
        moving: false,
    }];
    widen(&mut spots, &[name(&long(9))], 136, &[], None);
    assert_eq!(spots[0].free, 9);
}

#[test]
fn a_label_that_fills_its_slot_exactly_stays_on_one_line() {
    let label = named("frontend-api", "1k/m", Tone::Text);
    let g = placed(&[below(42, 80), below(102, 80)], &[label, name("x")], None);
    let label = named("abcdefghijklm", "1k/m", Tone::Text);
    assert_eq!(text_at(&g, 21, 21, 18), "frontend-api 1k/m.");
    let g = placed(&[below(42, 80)], &[label], None);
    assert_eq!(text_at(&g, 21, 21, 18), "abcdefghijklm 1k/m");
}
