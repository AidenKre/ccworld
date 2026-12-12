//! Tests that labels avoid nothing: each hangs at the one spot its own anchor gives, over
//! whatever else is there, and no ship, label or taken cell moves it.

use super::*;

fn seg(s: &str) -> Vec<Seg> {
    vec![(s.to_string(), Tone::Bright)]
}

/// The anchor of a label that starts at pixel `left`, under pixel row `foot`.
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

/// A name and a figure, as a ship's label has them.
fn named(name: &str, figure: &str) -> Vec<Seg> {
    vec![
        (name.to_string(), Tone::Bright),
        (format!(" {figure}"), Tone::Text),
    ]
}

#[test]
fn a_label_hangs_in_the_same_place_alone_and_among_twelve_ships() {
    let mine = below(120, 90);
    let label = named("api", "840/min");
    let mut alone = TextGrid::new(MIN_COLS, MIN_ROWS);
    let spot = place_labels(
        &mut alone,
        &[mine],
        std::slice::from_ref(&label),
        (2, 4),
        None,
    )[0];
    for position in 0..12 {
        let mut anchors: Vec<LabelAnchor> = (0..12)
            .map(|i| below(20 + 20 * i, 60 + 3 * (i % 4)))
            .collect();
        let mut labels: Vec<Vec<Seg>> = (0..12)
            .map(|i| named(&format!("s{i}"), "done 2m"))
            .collect();
        anchors[position] = mine;
        labels[position] = label.clone();
        let mut crowd = TextGrid::new(MIN_COLS, MIN_ROWS);
        let at = place_labels(&mut crowd, &anchors, &labels, (2, 4), None);
        assert_eq!(at[position], spot, "position {position}");
        assert_eq!(text_at(&crowd, spot.0, spot.1, 11), "api 840/min");
    }
}

#[test]
fn a_label_over_taken_cells_is_drawn_whole_on_them() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    for row in 1..=36 {
        g.put(0, row, &seg(&"#".repeat(usize::from(MIN_COLS))));
    }
    let at = place_labels(&mut g, &[below(42, 80)], &[seg("one")], (2, 4), None);
    assert_eq!(at, vec![(21, 21)]);
    assert_eq!(text_at(&g, 20, 21, 5), "#one#");
    assert_eq!(text_at(&g, 20, 20, 5), "#####");
}

#[test]
fn a_label_with_cells_taken_next_to_it_does_not_give_up_its_words() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.put(20, 21, &seg("<"));
    g.put(31, 21, &seg(">"));
    let long = named("name", "limit");
    let at = place_labels(&mut g, &[below(42, 80)], &[long], (2, 4), None);
    assert_eq!(at, vec![(21, 21)]);
    assert_eq!(text_at(&g, 20, 21, 12), "<name limit>");
}

#[test]
fn a_blocked_or_errored_label_keeps_its_spot_among_others() {
    for tone in [Tone::Alert, Tone::Danger] {
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        let hot = vec![
            ("ab".to_string(), Tone::Bright),
            (" ask 3m".to_string(), tone),
        ];
        let boxes = [below(42, 80), below(42, 80), below(44, 80)];
        let labels = [seg("xxxxxxxx"), hot, seg("yyyyyyyy")];
        let at = place_labels(&mut g, &boxes, &labels, (2, 4), Some(1));
        assert_eq!(at, vec![(21, 21), (21, 21), (22, 21)]);
        assert_eq!(text_at(&g, 21, 21, 9), "ab ask 3m");
        assert_eq!(
            g.get(24, 21).map(|c| c.1),
            Some(tone),
            "the figure keeps its tone"
        );
    }
}

#[test]
fn two_ships_passing_each_other_give_overlapping_labels_and_neither_moves() {
    let still = below(100, 80);
    let steady = place_labels(
        &mut TextGrid::new(MIN_COLS, MIN_ROWS),
        &[still],
        &[named("still", "done 1m")],
        (2, 4),
        None,
    )[0];
    let mut covered = 0;
    for step in 0..30 {
        let left = 40 + 6 * step;
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        let labels = [named("still", "done 1m"), named("mover", "840/min")];
        let at = place_labels(&mut g, &[still, below(left, 80)], &labels, (2, 4), None);
        assert_eq!(at[0], steady, "step {step}: the ship at rest moved");
        assert_eq!(at[1], (to_u16(left / 2), 21), "step {step}: the mover");
        covered += usize::from(at[1].0.abs_diff(at[0].0) < 12);
    }
    assert!(covered > 3, "the labels met on {covered} steps");
}

#[test]
fn a_row_of_docked_ships_keeps_each_label_in_its_own_slot() {
    // Berths 21 pixels apart at pixel multiplier 1: 9 cells for each label.
    let room = Some(21);
    let anchors: Vec<LabelAnchor> = (0..3)
        .map(|i| LabelAnchor {
            left: 60 + 21 * i,
            below: 80,
            room,
        })
        .collect();
    let labels = [
        named("alpha", "done 3m"),
        named("beta-service", "limit"),
        named("gamma", "840/min"),
    ];
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut g, &anchors, &labels, (2, 4), None);
    assert_eq!(at, vec![(30, 21), (40, 21), (51, 21)]);
    assert_eq!(text_at(&g, 29, 21, 33), ".alpha.....beta-ser…..gamma......");
    assert_eq!(text_at(&g, 29, 22, 33), ".done 3m...limit......840/min....");
}

#[test]
fn a_slot_gives_its_label_the_cells_of_the_pitch_less_one_and_a_rounding_pixel() {
    assert_eq!(width_cells(Some(21), 2), 9);
    assert_eq!(width_cells(Some(43), 4), 9);
    assert_eq!(width_cells(Some(22), 2), 9);
    assert_eq!(width_cells(Some(23), 2), 10);
    assert_eq!(width_cells(Some(3), 2), 1, "never less than one cell");
    assert_eq!(width_cells(Some(-5), 2), 1);
    assert_eq!(width_cells(None, 2), 18);
    assert_eq!(width_cells(None, 4), 18);
}

#[test]
fn a_ship_with_no_berth_gets_the_cap_and_a_second_line_past_it() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let one = named("frontend", "840/min");
    let two = named("frontend-redesign", "840/min");
    let at = place_labels(
        &mut g,
        &[below(42, 80), below(122, 80)],
        &[one, two],
        (2, 4),
        None,
    );
    assert_eq!(at, vec![(21, 21), (61, 21)]);
    assert_eq!(text_at(&g, 21, 21, 16), "frontend 840/min");
    assert_eq!(text_at(&g, 21, 22, 16), "................");
    assert_eq!(text_at(&g, 61, 21, 18), "frontend-redesign.");
    assert_eq!(text_at(&g, 61, 22, 7), "840/min");
}

#[test]
fn an_empty_label_draws_nothing_and_still_has_its_spot() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut g, &[below(42, 80)], &[Vec::new()], (2, 4), None);
    assert_eq!(at, vec![(21, 21)]);
    assert_eq!(g.cells(), Vec::new());
}
