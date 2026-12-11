//! Tests that labels keep off the ships: a row clear of every ship's box first, then the name
//! alone clear of them, and only then the whole label over a ship.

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
fn a_label_takes_a_row_clear_of_the_ships_before_a_nearer_one_over_a_ship() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    // The second ship's box covers rows 21 and 22 under the first ship's own label row.
    let other = LabelBox {
        x0: 40,
        top: 84,
        x1: 60,
        waterline: 90,
        above: false,
    };
    let at = place_labels(
        &mut g,
        &[below(40, 80), other],
        &[seg("one"), seg("two")],
        (2, 4),
        Some(1),
    );
    assert_eq!(at[1], Some((21, 23)));
    assert_eq!(
        at[0],
        Some((21, 24)),
        "rows 21 and 22 lie on the second ship, 20 on its own"
    );
}

#[test]
fn a_name_clear_of_the_ships_comes_before_the_whole_label_over_one() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    // A ship right of the first one, under every row the whole label could take.
    let right = LabelBox {
        x0: 10,
        top: 0,
        x1: 60,
        waterline: 159,
        above: false,
    };
    let segs = vec![
        ("ab".to_string(), Tone::Bright),
        (" long state".to_string(), Tone::Quiet),
    ];
    let at = place_labels(
        &mut g,
        &[below(0, 80), right],
        &[segs, seg("x")],
        (2, 4),
        Some(1),
    );
    assert_eq!(at[0], Some((1, 21)));
    assert_eq!(text_at(&g, 1, 21, 3), "ab.");
}

#[test]
fn with_no_row_clear_of_the_ships_the_whole_label_goes_over_one() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let wall = LabelBox {
        x0: 0,
        top: 0,
        x1: 271,
        waterline: 159,
        above: false,
    };
    let at = place_labels(
        &mut g,
        &[below(40, 80), wall],
        &[seg("one"), seg("w")],
        (2, 4),
        Some(1),
    );
    assert_eq!(at[0], Some((21, 21)));
    assert_eq!(text_at(&g, 21, 21, 3), "one");
}

#[test]
fn a_span_is_clear_of_a_box_only_when_no_pixel_is_shared() {
    let b = LabelBox {
        x0: 10,
        top: 8,
        x1: 20,
        waterline: 15,
        above: false,
    };
    let cell = (2, 4);
    assert!(!clear_of(&[b], (5, 3), 1, cell));
    assert!(clear_of(&[b], (5, 4), 1, cell));
    assert!(clear_of(&[b], (5, 1), 1, cell));
    assert!(!clear_of(&[b], (5, 2), 1, cell));
    assert!(!clear_of(&[b], (0, 3), 6, cell));
    assert!(clear_of(&[b], (0, 3), 5, cell));
    assert!(!clear_of(&[b], (10, 3), 4, cell));
    assert!(clear_of(&[b], (11, 3), 4, cell));
    assert!(clear_of(&[], (5, 3), 1, cell));
}

#[test]
fn a_blocked_or_errored_label_keeps_its_state_over_a_ship_rather_than_losing_it() {
    for tone in [Tone::Alert, Tone::Danger] {
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        let right = LabelBox {
            x0: 10,
            top: 0,
            x1: 60,
            waterline: 159,
            above: false,
        };
        let segs = vec![
            ("ab".to_string(), Tone::Bright),
            (" permission".to_string(), tone),
        ];
        let at = place_labels(
            &mut g,
            &[below(0, 80), right],
            &[segs, seg("x")],
            (2, 4),
            Some(1),
        );
        assert_eq!(at[0], Some((1, 21)), "{tone:?}");
        assert_eq!(text_at(&g, 1, 21, 13), "ab permission", "{tone:?}");
    }
}

#[test]
fn a_blocked_label_slides_along_its_hull_to_keep_off_a_ship() {
    // A ship under the first one's label columns in every row it could take, but only up to
    // pixel 42: one column along, the label is clear of it and still under its own hull.
    let under = LabelBox {
        x0: 30,
        top: 84,
        x1: 42,
        waterline: 159,
        above: false,
    };
    let own = LabelBox {
        x0: 40,
        top: 0,
        x1: 60,
        waterline: 80,
        above: false,
    };
    for (tone, col) in [(Tone::Alert, 22), (Tone::Bright, 21)] {
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        let at = place_labels(
            &mut g,
            &[own, under],
            &[vec![("permission".to_string(), tone)], seg("x")],
            (2, 4),
            Some(1),
        );
        assert_eq!(at[0], Some((col, 21)), "{tone:?}");
    }
}

#[test]
fn urgent_labels_are_placed_from_the_middle_outward_and_the_rest_in_input_order() {
    // Two ships side by side right of the middle, the outer one first in the input.
    let at_x = |x0| LabelBox {
        x0,
        top: 0,
        x1: x0 + 20,
        waterline: 80,
        above: false,
    };
    for (tone, rows) in [(Tone::Alert, [22, 21]), (Tone::Bright, [21, 22])] {
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        let label = vec![("permission".to_string(), tone)];
        let at = place_labels(
            &mut g,
            &[at_x(190), at_x(180)],
            &[label.clone(), label],
            (2, 4),
            None,
        );
        assert_eq!(at[0].map(|a| a.1), Some(rows[0]), "{tone:?}");
        assert_eq!(at[1].map(|a| a.1), Some(rows[1]), "{tone:?}");
    }
}

#[test]
fn the_label_of_a_ship_under_way_slides_before_it_gives_up_what_it_says() {
    // A ship under way with its label above, and another whose hull starts a few columns
    // short of where that label would end.
    let own = LabelBox {
        x0: 70,
        top: 52,
        x1: 94,
        waterline: 68,
        above: true,
    };
    let other = LabelBox {
        x0: 116,
        top: 32,
        x1: 138,
        waterline: 48,
        above: true,
    };
    let segs = vec![
        ("lantern".to_string(), Tone::Bright),
        (" limit · resets 04:00".to_string(), Tone::Quiet),
    ];
    for (sailing, col, said) in [(true, 30, "lantern limit"), (false, 36, "lantern......")] {
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        let labels = std::slice::from_ref(&segs);
        let marks = Marks {
            sailing: &[sailing],
            ..Marks::default()
        };
        let at = place_labels_marked(&mut g, &[own, other], labels, (2, 4), marks);
        assert_eq!(at, [Some((col, 12))], "{sailing}");
        assert_eq!(text_at(&g, col, 12, 13), said, "{sailing}");
    }
}

#[test]
fn a_box_with_no_label_is_kept_clear_of_and_labelled_by_nothing() {
    // The second box covers the first one's own label row, 21, and has no label.
    let tower = LabelBox {
        x0: 40,
        top: 84,
        x1: 60,
        waterline: 87,
        above: false,
    };
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut g, &[below(40, 80)], &[seg("one")], (2, 4), None);
    assert_eq!(at, [Some((21, 21))]);
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut g, &[below(40, 80), tower], &[seg("one")], (2, 4), None);
    assert_eq!(at, [Some((21, 22))]);
    assert_eq!(text_at(&g, 21, 22, 3), "one");
    assert_eq!(g.cells().len(), 3);
}

#[test]
fn a_label_slides_past_a_tower_beside_its_hull_and_over_a_box_half_as_wide_it_does_not() {
    // The tower stands on the first cells of the label's usual spot and across every row it
    // could take: rows 17 to 27.
    let tower = |x1| LabelBox {
        x0: 42,
        top: 70,
        x1,
        waterline: 110,
        above: false,
    };
    let boxes = |x1| [below(40, 80), tower(x1)];
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut g, &boxes(47), &[seg("one")], (2, 4), None);
    assert_eq!(
        at,
        [Some((24, 21))],
        "the first spot to its right that is clear"
    );
    assert_eq!(text_at(&g, 24, 21, 3), "one");
    // A box half as wide as the hull, 10 of 20 pixels, is no tower: the label covers it.
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut g, &boxes(52), &[seg("one")], (2, 4), None);
    assert_eq!(at, [Some((21, 21))]);
}

#[test]
fn a_tower_exactly_at_the_labels_reach_counts_and_one_pixel_past_does_not() {
    // The reach is the hull's 20 pixels on each side plus the label's seven cells of 2 pixels:
    // from x 20 the right edge reaches 20 + 20 + 14 = 54, from x 0 the left one reaches -20.
    let tower = |x0, x1| LabelBox {
        x0,
        top: 0,
        x1,
        waterline: 80,
        above: false,
    };
    // A wide ship over the label's usual columns, 1 to 7, in every row it tries, rows 18 to 24.
    // Only when no row is clear does the label slide, and then it takes the first column past
    // the ship's right edge at x 16, which is column 9.
    let blocker = LabelBox {
        x0: -10,
        top: 68,
        x1: 16,
        waterline: 111,
        above: false,
    };
    let label = [seg("sevench")];
    let at = |t| {
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        place_labels(&mut g, &[below(0, 80), blocker, t], &label, (2, 4), None)
    };
    assert_eq!(at(tower(54, 58)), [Some((9, 21))], "x0 = 54 is in reach");
    assert_eq!(
        at(tower(55, 59)),
        [Some((1, 21))],
        "x0 = 55 is one pixel past"
    );
    // On the left the reach runs back 20 pixels from x 0, to x -20.
    assert_eq!(at(tower(-24, -20)), [Some((9, 21))], "x1 = -20 is in reach");
    assert_eq!(
        at(tower(-25, -21)),
        [Some((1, 21))],
        "x1 = -21 is one pixel past"
    );
}

#[test]
fn a_tower_far_from_a_label_does_not_make_it_slide() {
    // The label's usual spot, cells 1 to 7 of row 21, runs into the blocker, a hull half as
    // wide as the ship's own, so it is no tower; sliding right 10 cells would clear it.
    let blocker = LabelBox {
        x0: 10,
        top: 0,
        x1: 20,
        waterline: 159,
        above: false,
    };
    let tower = |x0| LabelBox {
        x0,
        top: 0,
        x1: x0 + 4,
        waterline: 159,
        above: false,
    };
    let segs = vec![
        ("ab".to_string(), Tone::Bright),
        (" cdef".to_string(), Tone::Quiet),
    ];
    for (x0, at, said) in [(40, (11, 21), "ab cdef"), (400, (1, 21), "ab.....")] {
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        let boxes = [below(0, 80), blocker, tower(x0)];
        let labels = [segs.clone(), seg("x"), seg("y")];
        let got = place_labels(&mut g, &boxes, &labels, (2, 4), None);
        assert_eq!(got[0], Some(at), "tower at {x0}");
        assert_eq!(text_at(&g, at.0, at.1, 7), said, "tower at {x0}");
    }
}
