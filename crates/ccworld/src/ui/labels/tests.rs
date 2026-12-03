//! Tests for the label grid.

use super::*;

fn seg(s: &str) -> Vec<Seg> {
    vec![(s.to_string(), Tone::Bright)]
}

fn below(x0: i32, waterline: i32) -> LabelBox {
    LabelBox {
        x0,
        top: 0,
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
fn put_writes_chars_with_tones_and_returns_the_next_column() {
    let mut g = TextGrid::new(COLS, ROWS);
    let segs = vec![
        ("ab".to_string(), Tone::Bright),
        ("c".to_string(), Tone::Dim),
    ];
    assert_eq!(g.put(3, 2, &segs), 6);
    assert_eq!(g.get(3, 2), Some(('a', Tone::Bright)));
    assert_eq!(g.get(4, 2), Some(('b', Tone::Bright)));
    assert_eq!(g.get(5, 2), Some(('c', Tone::Dim)));
    assert_eq!(g.get(6, 2), None);
    assert_eq!((g.cols(), g.rows()), (COLS, ROWS));
}

#[test]
fn put_clips_at_the_last_column() {
    let mut g = TextGrid::new(COLS, ROWS);
    assert_eq!(g.put(135, 1, &seg("a")), 136);
    assert_eq!(text_at(&g, 135, 1, 1), "a");
    assert_eq!(g.put(134, 2, &seg("abc")), 136);
    assert_eq!(text_at(&g, 134, 2, 2), "ab");
    assert_eq!(g.cells().len(), 3);
    assert_eq!(g.put(136, 3, &seg("x")), 136);
    assert_eq!(g.put(200, 3, &seg("x")), 136);
    assert!(g.cells().iter().all(|&(_, r, _, _)| r != 3));
}

#[test]
fn put_ignores_rows_outside_the_grid() {
    let mut g = TextGrid::new(COLS, ROWS);
    assert_eq!(g.put(0, 40, &seg("ab")), 2);
    assert_eq!(g.cells(), vec![]);
}

#[test]
fn a_letter_with_a_ring_is_one_cell() {
    let mut g = TextGrid::new(COLS, ROWS);
    assert_eq!(g.put(0, 1, &seg("å")), 1);
    assert_eq!(g.get(0, 1), Some(('å', Tone::Bright)));
}

#[test]
fn a_wide_char_takes_two_cells() {
    let mut g = TextGrid::new(COLS, ROWS);
    assert_eq!(g.put(0, 1, &seg("a漢b")), 4);
    assert_eq!(g.get(1, 1), Some(('漢', Tone::Bright)));
    assert_eq!(g.get(2, 1), Some((COVERED, Tone::Bright)));
    assert_eq!(g.get(3, 1), Some(('b', Tone::Bright)));
}

#[test]
fn a_wide_char_is_never_split_at_the_edge() {
    let mut g = TextGrid::new(COLS, ROWS);
    assert_eq!(g.put(134, 1, &seg("漢")), 136);
    assert_eq!(g.get(134, 1), Some(('漢', Tone::Bright)));
    assert_eq!(g.get(135, 1), Some((COVERED, Tone::Bright)));
    assert_eq!(g.put(135, 2, &seg("漢x")), 136);
    assert_eq!(g.get(135, 2), Some((' ', Tone::Bright)));
    assert_eq!(g.cells().len(), 3);
}

#[test]
fn overwriting_half_of_a_wide_pair_blanks_the_other_half() {
    let mut g = TextGrid::new(COLS, ROWS);
    g.put(4, 1, &seg("漢"));
    g.put(5, 1, &seg("x"));
    assert_eq!(g.get(4, 1), Some((' ', Tone::Text)));
    assert_eq!(g.get(5, 1), Some(('x', Tone::Bright)));
    g.put(4, 2, &seg("漢"));
    g.put(4, 2, &seg("x"));
    assert_eq!(g.get(4, 2), Some(('x', Tone::Bright)));
    assert_eq!(g.get(5, 2), Some((' ', Tone::Text)));
}

#[test]
fn is_free_checks_every_cell_of_the_span() {
    let mut g = TextGrid::new(COLS, ROWS);
    g.put(10, 5, &seg("ab"));
    assert!(g.is_free(8, 5, 2));
    assert!(!g.is_free(8, 5, 3));
    assert!(!g.is_free(11, 5, 4));
    assert!(g.is_free(12, 5, 4));
    assert!(g.is_free(10, 6, 2));
    assert!(g.is_free(134, 5, 10), "past the edge is ignored");
    assert!(!g.is_free(0, 40, 1), "outside the grid");
}

#[test]
fn cells_lists_occupied_cells_row_major() {
    let mut g = TextGrid::new(10, 5);
    g.put(5, 3, &seg("b"));
    g.put(7, 1, &seg("c"));
    g.put(2, 3, &seg("a"));
    assert_eq!(
        g.cells(),
        vec![
            (7, 1, 'c', Tone::Bright),
            (2, 3, 'a', Tone::Bright),
            (5, 3, 'b', Tone::Bright),
        ]
    );
}

#[test]
fn a_single_label_lands_below_its_hull() {
    let mut g = TextGrid::new(COLS, ROWS);
    let at = place_labels(&mut g, &[below(40, 80)], &[seg("ship")], (2, 4));
    assert_eq!(at, vec![(21, 21)]);
    assert_eq!(text_at(&g, 21, 21, 4), "ship");
    let mut g = TextGrid::new(COLS, ROWS);
    let at = place_labels(&mut g, &[below(40, 80)], &[seg("ship")], (4, 8));
    assert_eq!(at, vec![(11, 11)]);
    assert_eq!(text_at(&g, 11, 11, 4), "ship");
}

#[test]
fn a_label_marked_above_goes_above_the_ship() {
    let mut g = TextGrid::new(COLS, ROWS);
    let b = LabelBox {
        above: true,
        top: 80,
        ..below(40, 120)
    };
    let at = place_labels(&mut g, &[b], &[seg("hi")], (2, 4));
    assert_eq!(at, vec![(21, 19)]);
}

#[test]
fn colliding_labels_move_to_the_next_free_rows() {
    let mut g = TextGrid::new(COLS, ROWS);
    let boxes = [below(40, 80); 4];
    let labels = vec![seg("one"), seg("two"), seg("six"), seg("ten")];
    let at = place_labels(&mut g, &boxes, &labels, (2, 4));
    assert_eq!(at, vec![(21, 21), (21, 22), (21, 20), (21, 23)]);
}

#[test]
fn a_partly_overlapping_span_counts_as_a_collision() {
    let mut g = TextGrid::new(COLS, ROWS);
    let boxes = [below(40, 80), below(44, 80)];
    let at = place_labels(&mut g, &boxes, &[seg("abcd"), seg("ef")], (2, 4));
    assert_eq!(at, vec![(21, 21), (23, 22)]);
}

#[test]
fn rows_stay_between_1_and_36() {
    let mut g = TextGrid::new(COLS, ROWS);
    let low = [below(0, 4000); 3];
    let labels = vec![seg("a"), seg("b"), seg("c")];
    let at = place_labels(&mut g, &low, &labels, (2, 4));
    assert_eq!(at, vec![(1, 36), (1, 35), (1, 34)]);
    let mut g = TextGrid::new(COLS, ROWS);
    let high = LabelBox {
        above: true,
        top: -50,
        ..below(0, 0)
    };
    let at = place_labels(&mut g, &[high; 3], &labels, (2, 4));
    assert_eq!(at, vec![(1, 1), (1, 2), (1, 3)]);
}

#[test]
fn with_no_free_row_the_label_overwrites_the_first() {
    let mut g = TextGrid::new(COLS, ROWS);
    let boxes = [below(40, 80); 8];
    let labels: Vec<Vec<Seg>> = (0..8).map(|i| seg(&format!("s{i}"))).collect();
    let at = place_labels(&mut g, &boxes, &labels, (2, 4));
    assert_eq!(at[6], (21, 18));
    assert_eq!(at[7], (21, 21));
    assert_eq!(text_at(&g, 21, 21, 2), "s7");
}

#[test]
fn labels_shift_left_near_the_right_edge_and_stop_at_column_0() {
    let mut g = TextGrid::new(COLS, ROWS);
    let at = place_labels(&mut g, &[below(1000, 40)], &[seg("abcde")], (2, 4));
    assert_eq!(at, vec![(130, 11)]);
    assert_eq!(text_at(&g, 130, 11, 5), "abcde");
    let at = place_labels(&mut g, &[below(-30, 40)], &[seg("abc")], (2, 4));
    assert_eq!(at, vec![(0, 11)]);
    let long = "x".repeat(150);
    let at = place_labels(&mut g, &[below(100, 400)], &[seg(&long)], (2, 4));
    assert_eq!(at, vec![(0, 36)], "a label wider than the grid starts at 0");
}

#[test]
fn a_wide_label_is_measured_in_cells() {
    let mut g = TextGrid::new(COLS, ROWS);
    let at = place_labels(&mut g, &[below(1000, 40)], &[seg("漢漢")], (2, 4));
    assert_eq!(at, vec![(131, 11)]);
    assert_eq!(g.get(134, 11), Some((COVERED, Tone::Bright)));
}

#[test]
fn extra_boxes_or_labels_are_ignored() {
    let mut g = TextGrid::new(COLS, ROWS);
    let at = place_labels(&mut g, &[below(0, 0)], &[seg("a"), seg("b")], (2, 4));
    assert_eq!(at.len(), 1);
    let at = place_labels(&mut g, &[below(0, 0), below(0, 0)], &[seg("a")], (2, 4));
    assert_eq!(at.len(), 1);
}

#[test]
fn corners_write_the_four_marks() {
    let mut g = TextGrid::new(COLS, ROWS);
    let b = LabelBox {
        x0: 40,
        top: 40,
        x1: 100,
        waterline: 80,
        above: false,
    };
    corners(&mut g, &b, (2, 4));
    assert_eq!(text_at(&g, 19, 10, 2), "┌─");
    assert_eq!(text_at(&g, 50, 10, 2), "─┐");
    assert_eq!(text_at(&g, 19, 20, 2), "└─");
    assert_eq!(text_at(&g, 50, 20, 2), "─┘");
    assert_eq!(g.cells().len(), 8);
    assert!(g.cells().iter().all(|c| c.3 == Tone::Alert));
}

#[test]
fn corners_stay_inside_the_grid() {
    let mut g = TextGrid::new(COLS, ROWS);
    let b = LabelBox {
        x0: -20,
        top: -20,
        x1: 1000,
        waterline: 4000,
        above: false,
    };
    corners(&mut g, &b, (2, 4));
    assert_eq!(text_at(&g, 0, 1, 2), "┌─");
    assert_eq!(text_at(&g, 134, 1, 2), "─┐");
    assert_eq!(g.cells().len(), 4, "the bottom marks are off the grid");
}

#[test]
fn get_past_the_last_column_does_not_read_the_next_row() {
    let mut g = TextGrid::new(COLS, ROWS);
    g.put(0, 1, &seg("x"));
    assert_eq!(g.get(0, 1), Some(('x', Tone::Bright)));
    assert_eq!(g.get(COLS, 0), None);
    assert_eq!(g.get(0, ROWS), None);
}

#[test]
fn overwriting_a_narrow_char_leaves_the_next_cell_untouched() {
    let mut g = TextGrid::new(COLS, ROWS);
    g.put(4, 1, &seg("ab"));
    g.put(4, 1, &seg("x"));
    assert_eq!(g.get(4, 1), Some(('x', Tone::Bright)));
    assert_eq!(g.get(5, 1), Some(('b', Tone::Bright)));
}
