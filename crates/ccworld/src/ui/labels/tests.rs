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

/// The spots of a run where no label was left out.
fn all(at: Vec<Option<(u16, u16)>>) -> Vec<(u16, u16)> {
    at.into_iter().map(|a| a.expect("label placed")).collect()
}

fn text_at(g: &TextGrid, col: u16, row: u16, len: u16) -> String {
    (col..col + len)
        .map(|c| g.get(c, row).map_or('.', |(ch, _)| ch))
        .collect()
}

#[test]
fn put_writes_chars_with_tones_and_returns_the_next_column() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let segs = vec![
        ("ab".to_string(), Tone::Bright),
        ("c".to_string(), Tone::Dim),
    ];
    assert_eq!(g.put(3, 2, &segs), 6);
    assert_eq!(g.get(3, 2), Some(('a', Tone::Bright)));
    assert_eq!(g.get(4, 2), Some(('b', Tone::Bright)));
    assert_eq!(g.get(5, 2), Some(('c', Tone::Dim)));
    assert_eq!(g.get(6, 2), None);
    assert_eq!((g.cols(), g.rows()), (MIN_COLS, MIN_ROWS));
}

#[test]
fn put_clips_at_the_last_column() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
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
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    assert_eq!(g.put(0, 40, &seg("ab")), 2);
    assert_eq!(g.cells(), vec![]);
}

#[test]
fn a_letter_with_a_ring_is_one_cell() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    assert_eq!(g.put(0, 1, &seg("å")), 1);
    assert_eq!(g.get(0, 1), Some(('å', Tone::Bright)));
}

#[test]
fn a_wide_char_takes_two_cells() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    assert_eq!(g.put(0, 1, &seg("a漢b")), 4);
    assert_eq!(g.get(1, 1), Some(('漢', Tone::Bright)));
    assert_eq!(g.get(2, 1), Some((COVERED, Tone::Bright)));
    assert_eq!(g.get(3, 1), Some(('b', Tone::Bright)));
}

#[test]
fn a_wide_char_is_never_split_at_the_edge() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    assert_eq!(g.put(134, 1, &seg("漢")), 136);
    assert_eq!(g.get(134, 1), Some(('漢', Tone::Bright)));
    assert_eq!(g.get(135, 1), Some((COVERED, Tone::Bright)));
    assert_eq!(g.put(135, 2, &seg("漢x")), 136);
    assert_eq!(g.get(135, 2), Some((' ', Tone::Bright)));
    assert_eq!(g.cells().len(), 3);
}

#[test]
fn overwriting_half_of_a_wide_pair_blanks_the_other_half() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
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
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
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
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = all(place_labels(
        &mut g,
        &[below(40, 80)],
        &[seg("ship")],
        (2, 4),
        None,
    ));
    assert_eq!(at, vec![(21, 21)]);
    assert_eq!(text_at(&g, 21, 21, 4), "ship");
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = all(place_labels(
        &mut g,
        &[below(40, 80)],
        &[seg("ship")],
        (4, 8),
        None,
    ));
    assert_eq!(at, vec![(11, 11)]);
    assert_eq!(text_at(&g, 11, 11, 4), "ship");
}

#[test]
fn a_label_marked_above_goes_above_the_ship() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let b = LabelBox {
        above: true,
        top: 80,
        ..below(40, 120)
    };
    let at = all(place_labels(&mut g, &[b], &[seg("hi")], (2, 4), None));
    assert_eq!(at, vec![(21, 19)]);
}

#[test]
fn colliding_labels_move_to_the_next_free_rows() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let boxes = [below(40, 80); 4];
    let labels = vec![seg("one"), seg("two"), seg("six"), seg("ten")];
    let at = all(place_labels(&mut g, &boxes, &labels, (2, 4), None));
    // Row 20 holds the ship's own waterline, so it is taken only once every row clear of it is.
    assert_eq!(at, vec![(21, 21), (21, 22), (21, 23), (21, 24)]);
}

#[test]
fn a_partly_overlapping_span_counts_as_a_collision() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let boxes = [below(40, 80), below(44, 80)];
    let at = all(place_labels(
        &mut g,
        &boxes,
        &[seg("abcd"), seg("ef")],
        (2, 4),
        None,
    ));
    assert_eq!(at, vec![(21, 21), (23, 22)]);
}

#[test]
fn rows_stay_between_1_and_36() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let low = [below(0, 4000); 3];
    let labels = vec![seg("a"), seg("b"), seg("c")];
    let at = all(place_labels(&mut g, &low, &labels, (2, 4), None));
    assert_eq!(at, vec![(1, 36), (1, 35), (1, 34)]);
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let high = LabelBox {
        above: true,
        top: -50,
        ..below(0, 0)
    };
    let at = all(place_labels(&mut g, &[high; 3], &labels, (2, 4), None));
    assert_eq!(at, vec![(1, 1), (1, 2), (1, 3)]);
}

#[test]
fn labels_that_only_touch_are_moved_apart() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let boxes = [below(40, 80), below(48, 80)];
    let at = all(place_labels(
        &mut g,
        &boxes,
        &[seg("abcd"), seg("ef")],
        (2, 4),
        None,
    ));
    assert_eq!(at, vec![(21, 21), (25, 22)]);
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = all(place_labels(
        &mut g,
        &[below(40, 80), below(52, 80)],
        &[seg("abcd"), seg("ef")],
        (2, 4),
        None,
    ));
    assert_eq!(at, vec![(21, 21), (27, 21)]);
}

#[test]
fn with_no_free_row_a_label_shrinks_to_its_name_then_is_left_out() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    // A wall at column 40 across every row a label near row 21 may use.
    for r in 18..=24 {
        g.put(40, r, &seg("|"));
    }
    let two = |name: &str, rest: &str| {
        vec![
            (name.to_string(), Tone::Bright),
            (rest.to_string(), Tone::Quiet),
        ]
    };
    let boxes = [below(60, 80), below(40, 80)];
    let labels = [two("n1", " limit!!"), two(&"b".repeat(25), " limit")];
    let at = place_labels(&mut g, &boxes, &labels, (2, 4), None);
    // Column 31 for ten cells would run into the wall: only the name is written.
    assert_eq!(at, vec![Some((31, 21)), None]);
    assert_eq!(text_at(&g, 31, 21, 10), "n1.......|");
    assert_eq!(text_at(&g, 21, 21, 10), "..........");
}

#[test]
fn the_kept_label_goes_first_and_is_never_left_out() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let boxes = [below(40, 80); 8];
    let labels: Vec<Vec<Seg>> = (0..8).map(|i| seg(&format!("s{i}"))).collect();
    let at = place_labels(&mut g, &boxes, &labels, (2, 4), Some(7));
    assert_eq!(at[7], Some((21, 21)));
    assert_eq!(text_at(&g, 21, 21, 2), "s7");
    assert_eq!(at[0], Some((21, 22)));
    assert_eq!(
        at.iter().flatten().count(),
        7,
        "the eighth of eight has no row"
    );
    // A kept label with no free row overwrites the one beside its hull.
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.put(0, 21, &[("x".repeat(100), Tone::Dim)]);
    for r in [22, 20, 23, 19, 24, 18] {
        g.put(0, r, &[("x".repeat(100), Tone::Dim)]);
    }
    let at = place_labels(&mut g, &[below(40, 80)], &[seg("me")], (2, 4), Some(0));
    assert_eq!(at, vec![Some((21, 21))]);
    assert_eq!(text_at(&g, 21, 21, 2), "me");
}

#[test]
fn blocked_then_errored_labels_are_placed_right_after_the_kept_one() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let boxes = [below(40, 80); 8];
    let labels: Vec<Vec<Seg>> = (0..8)
        .map(|i| {
            let tone = match i {
                7 => Tone::Alert,
                6 => Tone::Danger,
                _ => Tone::Quiet,
            };
            vec![(format!("s{i}"), Tone::Bright), (" st".to_string(), tone)]
        })
        .collect();
    let at = place_labels(&mut g, &boxes, &labels, (2, 4), Some(0));
    assert_eq!(at[0], Some((21, 21)));
    assert_eq!(at[7], Some((21, 22)), "blocked next");
    assert_eq!(at[6], Some((21, 23)), "error after it");
    assert_eq!(at[1], Some((21, 24)));
    assert_eq!(at[5], None, "a plain label is the one cut");
}

#[test]
fn a_keep_past_the_last_label_keeps_nothing() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.put(0, 21, &[("x".repeat(100), Tone::Dim)]);
    for r in [22, 20, 23, 19, 24, 18] {
        g.put(0, r, &[("x".repeat(100), Tone::Dim)]);
    }
    let at = place_labels(&mut g, &[below(40, 80)], &[seg("me")], (2, 4), Some(1));
    assert_eq!(at, vec![None], "no row and nothing to force");
}

/// A fixed pseudo-random sequence, so the property test is the same on every run.
fn lcg(state: &mut u64) -> i32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    i32::try_from(*state >> 40).unwrap_or(0)
}

#[test]
fn random_fleets_never_overlap_each_other_or_the_top_bar() {
    let mut state = 7;
    for round in 0..300 {
        let n = usize::try_from(lcg(&mut state) % 14).unwrap_or(0) + 1;
        let cell = if round % 2 == 0 { (2, 4) } else { (4, 8) };
        let boxes: Vec<LabelBox> = (0..n)
            .map(|_| LabelBox {
                above: lcg(&mut state) % 3 == 0,
                top: lcg(&mut state) % 250,
                ..below(lcg(&mut state) % 280 - 4, lcg(&mut state) % 300)
            })
            .collect();
        let labels: Vec<Vec<Seg>> = (0..n)
            .map(|i| {
                let long = "x".repeat(usize::try_from(lcg(&mut state) % 30).unwrap_or(0) + 1);
                vec![(format!("n{i}"), Tone::Bright), (long, Tone::Quiet)]
            })
            .collect();
        let keep = usize::try_from(lcg(&mut state)).unwrap_or(0) % n;
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        g.put(0, 0, &[("top bar".to_string(), Tone::Text)]);
        let at = place_labels(&mut g, &boxes, &labels, cell, Some(keep));
        assert!(at[keep].is_some(), "round {round}: the kept label is drawn");
        for (i, spot) in at.iter().enumerate() {
            let Some(&(col, row)) = spot.as_ref() else {
                continue;
            };
            assert!(row >= 1, "round {round}: label {i} on the top bar");
            // A label written over by another would have lost its name.
            let name = &labels[i][0].0;
            let len = u16::try_from(name.len()).unwrap_or(0);
            assert_eq!(
                text_at(&g, col, row, len),
                *name,
                "round {round}: label {i}"
            );
            let full: String = labels[i].iter().map(|(t, _)| t.as_str()).collect();
            let shown = text_at(&g, col, row, u16::try_from(full.len()).unwrap_or(0));
            let after = |n: usize| text_at(&g, col + u16::try_from(n).unwrap_or(0), row, 1);
            assert!(
                shown == full && after(full.len()) == "." || after(name.len()) == ".",
                "round {round}: {shown}"
            );
        }
        assert_eq!(text_at(&g, 0, 0, 7), "top bar");
    }
}

#[test]
fn labels_shift_left_near_the_right_edge_and_stop_at_column_0() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = all(place_labels(
        &mut g,
        &[below(1000, 40)],
        &[seg("abcde")],
        (2, 4),
        None,
    ));
    assert_eq!(at, vec![(130, 11)]);
    assert_eq!(text_at(&g, 130, 11, 5), "abcde");
    let at = all(place_labels(
        &mut g,
        &[below(-30, 40)],
        &[seg("abc")],
        (2, 4),
        None,
    ));
    assert_eq!(at, vec![(0, 11)]);
    let long = "x".repeat(150);
    let at = all(place_labels(
        &mut g,
        &[below(100, 400)],
        &[seg(&long)],
        (2, 4),
        None,
    ));
    assert_eq!(at, vec![(0, 36)], "a label wider than the grid starts at 0");
}

#[test]
fn a_wide_label_is_measured_in_cells() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = all(place_labels(
        &mut g,
        &[below(1000, 40)],
        &[seg("漢漢")],
        (2, 4),
        None,
    ));
    assert_eq!(at, vec![(131, 11)]);
    assert_eq!(g.get(134, 11), Some((COVERED, Tone::Bright)));
}

#[test]
fn extra_boxes_or_labels_are_ignored() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = all(place_labels(
        &mut g,
        &[below(0, 0)],
        &[seg("a"), seg("b")],
        (2, 4),
        None,
    ));
    assert_eq!(at.len(), 1);
    let at = all(place_labels(
        &mut g,
        &[below(0, 0), below(0, 0)],
        &[seg("a")],
        (2, 4),
        None,
    ));
    assert_eq!(at.len(), 1);
}

#[test]
fn a_reserved_cell_draws_nothing_and_is_never_written_over() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.reserve(19, 10);
    assert_eq!(g.get(19, 10), Some((RESERVED, Tone::Dim)));
    assert!(!g.is_free(19, 10, 1));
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
