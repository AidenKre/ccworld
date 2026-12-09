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
    let mut g = TextGrid::new(COLS, ROWS);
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
    let mut g = TextGrid::new(COLS, ROWS);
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
    let mut g = TextGrid::new(COLS, ROWS);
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
        let mut g = TextGrid::new(COLS, ROWS);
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
        let mut g = TextGrid::new(COLS, ROWS);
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
        let mut g = TextGrid::new(COLS, ROWS);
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
        let mut g = TextGrid::new(COLS, ROWS);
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
fn a_label_whose_near_rows_the_selection_frame_took_goes_to_the_nearest_row_with_room() {
    let own = LabelBox {
        x0: 94,
        top: 51,
        x1: 117,
        waterline: 68,
        above: true,
    };
    let said = "lantern limit · resets 04:00";
    let segs = vec![
        ("lantern".to_string(), Tone::Quiet),
        (" limit · resets 04:00".to_string(), Tone::Quiet),
    ];
    let ring = |g: &mut TextGrid| {
        for col in 55..=72 {
            g.reserve(col, 7);
            g.reserve(col, 14);
        }
        for row in 7..=14 {
            g.reserve(55, row);
            g.reserve(72, row);
        }
    };
    let bare = TextGrid::new(COLS, ROWS);
    for (aware, want) in [(false, None), (true, Some((48, 6)))] {
        let mut g = TextGrid::new(COLS, ROWS);
        ring(&mut g);
        let marks = Marks {
            bare: aware.then_some(&bare),
            ..Marks::default()
        };
        let at = place_labels_marked(&mut g, &[own], std::slice::from_ref(&segs), (2, 4), marks);
        assert_eq!(at, [want], "aware {aware}");
        if let Some((col, row)) = want {
            assert_eq!(text_at(&g, col, row, 28), said);
        }
    }
}

/// A box whose label wants row 11 at column 48, and a text of 28 cells.
const OWN: LabelBox = LabelBox {
    x0: 94,
    top: 51,
    x1: 117,
    waterline: 68,
    above: true,
};

fn long_label() -> Vec<Seg> {
    vec![
        ("lantern".to_string(), Tone::Quiet),
        (" limit · resets 04:00".to_string(), Tone::Quiet),
    ]
}

#[test]
fn a_label_the_frame_displaced_never_goes_more_than_a_few_rows_from_its_ship() {
    let bare = TextGrid::new(COLS, ROWS);
    // Column 55 is taken from row 1 down to row 30: the only free rows are 31 and below, and
    // far past the near rows.
    let mut g = TextGrid::new(COLS, ROWS);
    for row in 1..=30 {
        g.reserve(55, row);
    }
    let marks = Marks {
        bare: Some(&bare),
        ..Marks::default()
    };
    let segs = long_label();
    let at = place_labels_marked(&mut g, &[OWN], std::slice::from_ref(&segs), (2, 4), marks);
    assert_eq!(at, [None]);
    // With column 55 free from row 5 up (a row 6 away from the wished one), it goes there.
    let mut g = TextGrid::new(COLS, ROWS);
    for row in 6..=30 {
        g.reserve(55, row);
    }
    let at = place_labels_marked(&mut g, &[OWN], std::slice::from_ref(&segs), (2, 4), marks);
    assert_eq!(at, [Some((48, 5))]);
}

#[test]
fn a_label_the_frame_displaced_is_left_out_before_it_is_put_over_another_ship() {
    let bare = TextGrid::new(COLS, ROWS);
    // The frame takes rows 8 to 14 at column 55; the label's own hull holds rows 12 to 17 and
    // another ship rows 4 to 7 at its columns. A row over that ship is free, and not allowed.
    let mut g = TextGrid::new(COLS, ROWS);
    for row in 8..=14 {
        g.reserve(55, row);
    }
    let other = LabelBox {
        x0: 100,
        top: 16,
        x1: 140,
        waterline: 31,
        above: true,
    };
    let marks = Marks {
        bare: Some(&bare),
        ..Marks::default()
    };
    let segs = [long_label(), long_label()];
    let at = place_labels_marked(&mut g, &[OWN, other], &segs, (2, 4), marks);
    assert_eq!(at[0], None);
}

#[test]
fn a_label_the_frame_did_not_displace_is_placed_as_without_a_selection() {
    let bare = TextGrid::new(COLS, ROWS);
    let segs = long_label();
    let alone = |marks: Marks, g: &mut TextGrid| {
        place_labels_marked(g, &[OWN], std::slice::from_ref(&segs), (2, 4), marks)
    };
    let without = alone(Marks::default(), &mut TextGrid::new(COLS, ROWS));
    // A ring on the far side of the screen takes nothing the label wants.
    let mut g = TextGrid::new(COLS, ROWS);
    for col in 100..=120 {
        g.reserve(col, 20);
    }
    let marks = Marks {
        bare: Some(&bare),
        ..Marks::default()
    };
    assert_eq!(alone(marks, &mut g), without);
    assert_eq!(without, [Some((48, 11))]);
}
