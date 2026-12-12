//! Tests for the label grid.

use super::*;

fn seg(s: &str) -> Vec<Seg> {
    vec![(s.to_string(), Tone::Bright)]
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
    let at = place_labels(&mut g, &[below(42, 80)], &[seg("ship")], (2, 4), None);
    assert_eq!(at, vec![(21, 21)]);
    assert_eq!(text_at(&g, 21, 21, 4), "ship");
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut g, &[below(44, 80)], &[seg("ship")], (4, 8), None);
    assert_eq!(at, vec![(11, 11)]);
    assert_eq!(text_at(&g, 11, 11, 4), "ship");
}

#[test]
fn a_label_starts_on_the_row_after_the_one_its_anchor_ends_in() {
    let row = |foot: i32| {
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        place_labels(&mut g, &[below(42, foot)], &[seg("hi")], (2, 4), None)[0].1
    };
    assert_eq!(row(76), 20, "pixel 76 is the first pixel of row 19");
    assert_eq!(row(79), 20);
    assert_eq!(row(80), 21);
    assert_eq!(row(83), 21);
    let col = |left: i32| {
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        place_labels(&mut g, &[below(left, 80)], &[seg("hi")], (2, 4), None)[0].0
    };
    assert_eq!((col(41), col(42), col(43), col(44)), (20, 21, 21, 22));
}

#[test]
fn labels_of_ships_at_one_spot_share_it_and_the_later_one_is_drawn_over() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let boxes = [below(42, 80); 4];
    let labels = vec![seg("one"), seg("two"), seg("six"), seg("ten")];
    let at = place_labels(&mut g, &boxes, &labels, (2, 4), None);
    assert_eq!(at, vec![(21, 21); 4], "no label gives way to another");
    assert_eq!(text_at(&g, 21, 21, 3), "ten");
    assert_eq!(text_at(&g, 21, 22, 3), "...");
}

#[test]
fn a_partly_overlapping_span_is_drawn_over_and_nothing_moves() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let boxes = [below(42, 80), below(46, 80)];
    let at = place_labels(&mut g, &boxes, &[seg("abcd"), seg("ef")], (2, 4), None);
    assert_eq!(at, vec![(21, 21), (23, 21)]);
    assert_eq!(text_at(&g, 21, 21, 4), "abef");
}

#[test]
fn rows_stay_between_1_and_35_for_the_first_line() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let low = [below(2, 4000); 3];
    let labels = vec![seg("a"), seg("b"), seg("c")];
    let at = place_labels(&mut g, &low, &labels, (2, 4), None);
    assert_eq!(
        at,
        vec![(1, 35); 3],
        "the panel's rows and the one above stay free"
    );
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut g, &[below(2, -50); 3], &labels, (2, 4), None);
    assert_eq!(at, vec![(1, 1); 3], "the top bar stays free");
}

#[test]
fn labels_that_only_touch_stay_where_they_are() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let boxes = [below(42, 80), below(50, 80)];
    let at = place_labels(&mut g, &boxes, &[seg("abcd"), seg("ef")], (2, 4), None);
    assert_eq!(at, vec![(21, 21), (25, 21)]);
    assert_eq!(text_at(&g, 21, 21, 6), "abcdef");
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let boxes = [below(42, 80), below(54, 80)];
    let at = place_labels(&mut g, &boxes, &[seg("abcd"), seg("ef")], (2, 4), None);
    assert_eq!(at, vec![(21, 21), (27, 21)]);
    assert_eq!(text_at(&g, 21, 21, 8), "abcd..ef");
}

#[test]
fn a_label_is_written_over_text_already_in_its_cells() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    for r in 18..=24 {
        g.put(40, r, &seg("|"));
    }
    let two = |name: &str, rest: &str| {
        vec![
            (name.to_string(), Tone::Bright),
            (rest.to_string(), Tone::Quiet),
        ]
    };
    let boxes = [below(62, 80), below(42, 80)];
    let labels = [two("n1", " limit!!"), two("n2", " limit")];
    let at = place_labels(&mut g, &boxes, &labels, (2, 4), None);
    assert_eq!(at, vec![(31, 21), (21, 21)]);
    assert_eq!(text_at(&g, 31, 21, 10), "n1 limit!!");
    assert_eq!(text_at(&g, 21, 21, 10), "n2 limit..");
    assert_eq!(g.get(40, 21).map(|c| c.0), Some('!'), "the wall is covered");
    assert_eq!(g.get(40, 20).map(|c| c.0), Some('|'));
}

#[test]
fn the_top_label_is_drawn_last_over_the_others() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let boxes = [below(42, 80); 8];
    let labels: Vec<Vec<Seg>> = (0..8).map(|i| seg(&format!("s{i}"))).collect();
    let at = place_labels(&mut g, &boxes, &labels, (2, 4), Some(3));
    assert_eq!(at, vec![(21, 21); 8]);
    assert_eq!(text_at(&g, 21, 21, 2), "s3");
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    place_labels(&mut g, &boxes, &labels, (2, 4), None);
    assert_eq!(
        text_at(&g, 21, 21, 2),
        "s7",
        "the last in input order, else"
    );
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    place_labels(&mut g, &boxes, &labels, (2, 4), Some(0));
    assert_eq!(text_at(&g, 21, 21, 2), "s0");
}

#[test]
fn the_tone_of_a_figure_does_not_change_where_a_label_is_drawn() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let boxes = [below(42, 80); 8];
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
    assert_eq!(at, vec![(21, 21); 8], "blocked and failed ones too");
    assert_eq!(text_at(&g, 21, 21, 5), "s0 st");
    assert_eq!(g.get(24, 21).map(|c| c.1), Some(Tone::Quiet));
}

/// A name and a figure of `tone`.
fn named(name: &str, figure: &str, tone: Tone) -> Vec<Seg> {
    vec![(name.to_string(), Tone::Bright), (figure.to_string(), tone)]
}

#[test]
fn a_waiting_ships_label_keeps_one_blank_cell_between_its_first_cell_and_the_text_it_lies_over() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let boxes = [below(42, 80), below(52, 80)];
    let labels = [seg("harbour"), named("lantern", " plan 1s", Tone::Alert)];
    place_labels(&mut g, &boxes, &labels, (2, 4), None);
    assert_eq!(text_at(&g, 21, 21, 12), "harb lantern");
    assert_eq!(g.get(25, 21), Some((' ', Tone::Text)));
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let labels = [seg("harbour"), seg("lantern")];
    place_labels(&mut g, &boxes, &labels, (2, 4), None);
    assert_eq!(
        text_at(&g, 21, 21, 12),
        "harbolantern",
        "a quiet label does not"
    );
}

#[test]
fn a_waiting_ships_label_at_the_first_column_or_beside_nothing_blanks_nothing() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let waiting = named("ab", " plan", Tone::Alert);
    place_labels(
        &mut g,
        &[below(0, 80)],
        std::slice::from_ref(&waiting),
        (2, 4),
        None,
    );
    assert_eq!(text_at(&g, 0, 21, 3), "ab ");
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.put(20, 21, &seg("#"));
    place_labels(&mut g, &[below(42, 80)], &[waiting], (2, 4), None);
    assert_eq!(
        text_at(&g, 20, 21, 5),
        "#ab p",
        "the scene's text is not cleared"
    );
}

#[test]
fn a_second_line_is_drawn_over_the_first_lines_of_the_labels_to_its_right() {
    let waiting = named("anchorage", " permission 1s", Tone::Alert);
    let quiet = named("lantern", " 2k/m", Tone::Text);
    let boxes = [below(42, 80), below(48, 84)];
    for top in [None, Some(1)] {
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        place_labels(
            &mut g,
            &boxes,
            &[waiting.clone(), quiet.clone()],
            (2, 4),
            top,
        );
        assert_eq!(text_at(&g, 21, 21, 9), "anchorage", "{top:?}");
        assert_eq!(text_at(&g, 21, 22, 13), "permission 1s", "{top:?}");
    }
}

#[test]
fn a_second_line_does_not_cover_the_label_of_a_row_below_its_own() {
    let waiting = named("anchorage", " permission 1s", Tone::Alert);
    let quiet = named("lantern", " 2k/m", Tone::Text);
    let boxes = [below(42, 80), below(48, 88)];
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    place_labels(&mut g, &boxes, &[waiting, quiet], (2, 4), None);
    assert_eq!(text_at(&g, 24, 23, 12), "lantern 2k/m");
    assert_eq!(text_at(&g, 21, 22, 13), "permission 1s");
}

#[test]
fn the_selected_label_is_whole_when_labels_of_waiting_ships_lie_over_it() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let quiet = named("harbour", " 2k/m", Tone::Text);
    let waiting = named("lantern", " permission 1s", Tone::Alert);
    let boxes = [below(42, 80), below(46, 80), below(50, 80)];
    let labels = [waiting.clone(), waiting, quiet];
    place_labels(&mut g, &boxes, &labels, (2, 4), Some(2));
    assert_eq!(text_at(&g, 25, 21, 13), "harbour 2k/m.");
}

#[test]
fn a_top_label_past_the_last_one_draws_every_label_in_input_order() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(
        &mut g,
        &[below(42, 80), below(42, 80)],
        &[seg("me"), seg("it")],
        (2, 4),
        Some(5),
    );
    assert_eq!(at.len(), 2);
    assert_eq!(text_at(&g, 21, 21, 2), "it");
}

/// A fixed pseudo-random sequence, so the property test is the same on every run.
fn lcg(state: &mut u64) -> i32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    i32::try_from(*state >> 40).unwrap_or(0)
}

#[test]
fn a_labels_spot_and_text_are_the_same_with_any_other_labels_around() {
    let mut state = 7;
    for round in 0..300 {
        let n = usize::try_from(lcg(&mut state) % 14).unwrap_or(0) + 1;
        let cell = if round % 2 == 0 { (2, 4) } else { (4, 8) };
        let boxes: Vec<LabelAnchor> = (0..n)
            .map(|_| LabelAnchor {
                room: (lcg(&mut state) % 3 == 0).then_some(40 + lcg(&mut state) % 20),
                ..below(lcg(&mut state) % 280 - 4, lcg(&mut state) % 300)
            })
            .collect();
        let labels: Vec<Vec<Seg>> = (0..n)
            .map(|i| {
                let long = "x".repeat(usize::try_from(lcg(&mut state) % 30).unwrap_or(0) + 1);
                vec![
                    (format!("n{i}"), Tone::Bright),
                    (format!(" {long}"), Tone::Quiet),
                ]
            })
            .collect();
        let mut crowd = TextGrid::new(MIN_COLS, MIN_ROWS);
        crowd.put(0, 0, &seg("top bar"));
        let at = place_labels(&mut crowd, &boxes, &labels, cell, None);
        assert_eq!(at.len(), n, "round {round}");
        for i in 0..n {
            let mut alone = TextGrid::new(MIN_COLS, MIN_ROWS);
            let spot = place_labels(&mut alone, &boxes[i..=i], &labels[i..=i], cell, None);
            assert_eq!(spot, vec![at[i]], "round {round}: label {i} moved");
            assert!(at[i].1 >= 1, "round {round}: label {i} on the top bar");
        }
        assert_eq!(text_at(&crowd, 0, 0, 7), "top bar");
    }
}

#[test]
fn labels_shift_left_near_the_right_edge_and_stop_at_column_0() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut g, &[below(1002, 40)], &[seg("abcde")], (2, 4), None);
    assert_eq!(
        at,
        vec![(117, 11)],
        "the cap of 18 cells and one empty cell fit the grid"
    );
    assert_eq!(text_at(&g, 117, 11, 5), "abcde");
    let at = place_labels(&mut g, &[below(-28, 40)], &[seg("abc")], (2, 4), None);
    assert_eq!(at, vec![(0, 11)]);
    let long = "x".repeat(150);
    let wide = LabelAnchor {
        room: Some(10_000),
        ..below(200, 400)
    };
    let at = place_labels(&mut g, &[wide], &[seg(&long)], (2, 4), None);
    assert_eq!(at, vec![(0, 35)], "a label wider than the grid starts at 0");
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut g, &[below(200, 400)], &[seg(&long)], (2, 4), None);
    assert_eq!(
        at,
        vec![(100, 35)],
        "a ship with no berth cuts it to the cap"
    );
    assert_eq!(text_at(&g, 100, 35, 19), "xxxxxxxxxxxxxxxxx….");
}

#[test]
fn a_wide_label_is_measured_in_cells() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut g, &[below(1002, 40)], &[seg("漢漢")], (2, 4), None);
    assert_eq!(at, vec![(117, 11)]);
    assert_eq!(g.get(120, 11), Some((COVERED, Tone::Bright)));
    assert_eq!(g.get(121, 11), None, "two wide chars take four cells");
}

#[test]
fn extra_boxes_or_labels_are_ignored() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut g, &[below(0, 0)], &[seg("a"), seg("b")], (2, 4), None);
    assert_eq!(at.len(), 1);
    let at = place_labels(
        &mut g,
        &[below(0, 0), below(0, 0)],
        &[seg("a")],
        (2, 4),
        None,
    );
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
