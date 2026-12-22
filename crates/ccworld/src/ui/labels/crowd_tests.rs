//! Tests for labels with an agent count, whose words are cut to the width of their slot.

use super::*;

/// A label as `ship_label` shapes a blocked ship's, with a count when `agents` is not empty.
fn label(name: &str, figure: &str, tone: Tone, agents: &str) -> Vec<Seg> {
    let mut segs = vec![(name.to_string(), Tone::Bright), (figure.to_string(), tone)];
    if !agents.is_empty() {
        segs.push((" · ".to_string(), Tone::Dim));
        segs.push((agents.to_string(), Tone::Text));
    }
    segs
}

/// An anchor whose label wants column `col` and row `row`, with one-pixel cells.
fn at(col: i32, row: i32) -> LabelAnchor {
    LabelAnchor {
        left: col,
        below: row - 1,
        room: None,
    }
}

/// An anchor as [`at`] whose label may take `cells` cells: with one-pixel cells a slot of
/// `cells + 2` pixels gives that many.
fn slot(col: i32, row: i32, cells: i32) -> LabelAnchor {
    LabelAnchor {
        room: Some(cells + 2),
        ..at(col, row)
    }
}

fn row_text(g: &TextGrid, row: u16) -> String {
    (0..MIN_COLS)
        .map(|c| g.get(c, row).map_or(' ', |(ch, _)| ch))
        .collect::<String>()
        .trim()
        .to_string()
}

/// What of the label `api plan 5s · 2 agents` shows in a slot of `room` cells, as its first line,
/// a bar and its second line.
fn shown(room: i32) -> String {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let labels = [label("api", " plan 5s", Tone::Alert, "2 agents")];
    place_labels(&mut g, &[slot(10, 10, room)], &labels, (1, 1), None);
    format!("{}|{}", row_text(&g, 10), row_text(&g, 11))
}

#[test]
fn the_count_goes_on_the_second_line_and_is_cut_first() {
    // The whole label is 22 cells; its second line, without the name, 18, however narrow the
    // slot of the name is.
    assert_eq!(shown(22), "api plan 5s · 2 agents|");
    assert_eq!(shown(21), "api|plan 5s · 2 agents");
    assert_eq!(shown(18), "api|plan 5s · 2 agents");
    assert_eq!(shown(17), "api|plan 5s · 2 agents");
    assert_eq!(shown(11), "api|plan 5s · 2 agents");
    assert_eq!(shown(8), "api|plan 5s · 2 agents");
    assert_eq!(shown(7), "api|plan 5s · 2 agents");
    assert_eq!(shown(3), "api|plan 5s · 2 agents");
    assert_eq!(shown(2), "api|plan 5s · 2 agents");
}

#[test]
fn a_label_over_a_full_row_is_written_over_it_with_its_count() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let full = "#".repeat(usize::from(MIN_COLS));
    for row in 1..=36 {
        g.put(0, row, &[(full.clone(), Tone::Quiet)]);
    }
    let labels = [label("api", " plan 5s", Tone::Alert, "2 agents")];
    let spots = place_labels(&mut g, &[at(10, 10)], &labels, (1, 1), Some(0));
    assert_eq!(spots, [(10, 10)]);
    let (one, two) = (row_text(&g, 10), row_text(&g, 11));
    assert!(one.contains("#api#"), "{one}");
    assert!(two.contains("#plan 5s · 2 agents#"), "{two}");
}

#[test]
fn blocked_and_failed_labels_with_a_count_are_drawn_where_the_calm_ones_are() {
    let labels = [
        label("calm", " done 5m", Tone::Good, ""),
        label("bad", " error", Tone::Danger, "1 agent"),
        label("ask", " plan 5s", Tone::Alert, "2 agents"),
    ];
    let boxes = [slot(10, 10, 30); 3];
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let spots = place_labels(&mut g, &boxes, &labels, (1, 1), None);
    assert_eq!(spots, [(10, 10), (10, 10), (10, 10)]);
    assert_eq!(row_text(&g, 10), "ask plan 5s · 2 agents");
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    place_labels(&mut g, &boxes, &labels, (1, 1), Some(0));
    assert!(row_text(&g, 10).starts_with("calm done 5m"));
}

/// A count on one label changes nothing of another.
#[test]
fn a_count_never_costs_another_ship_its_figure() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let labels = [
        label("api", " plan 5s", Tone::Alert, "2 agents"),
        label("web", " done 5m", Tone::Good, ""),
    ];
    place_labels(&mut g, &[at(10, 10), at(24, 10)], &labels, (1, 1), None);
    assert_eq!(
        row_text(&g, 10),
        format!("api{}web done 5m", " ".repeat(11))
    );
    assert_eq!(row_text(&g, 11), "plan 5s · 2 agents");
}

/// With the count shown there are two rows and never a third.
#[test]
fn a_count_adds_no_row_below_the_second_line() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let labels = [
        label("api", " plan 5s", Tone::Alert, "2 agents"),
        label("web", " done 5m", Tone::Good, "3 agents"),
    ];
    let boxes = [at(10, 10), at(24, 10), at(40, 10)];
    place_labels(&mut g, &boxes, &labels, (1, 1), None);
    assert_eq!(row_text(&g, 12), "");
    assert_eq!(row_text(&g, 9), "");
    let rows: Vec<u16> = g.cells().iter().map(|c| c.1).collect();
    assert_eq!(
        (rows.iter().min(), rows.iter().max()),
        (Some(&10), Some(&11))
    );
}

#[test]
fn labels_that_fit_one_line_keep_their_counts_whole_beside_each_other() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let labels = [
        label("api", " plan 5s", Tone::Alert, "2 agents"),
        label("web", " done 5m", Tone::Good, "3 agents"),
    ];
    place_labels(
        &mut g,
        &[slot(10, 10, 28), slot(40, 10, 28)],
        &labels,
        (1, 1),
        None,
    );
    let want = format!(
        "api plan 5s · 2 agents{}web done 5m · 3 agents",
        " ".repeat(8)
    );
    assert_eq!(row_text(&g, 10), want);
    assert_eq!(row_text(&g, 11), "");
}

/// The text of the label that starts at `spot` on its second line, as far as `len` cells.
fn second(g: &TextGrid, spot: (u16, u16), len: u16) -> String {
    (spot.0..spot.0 + len)
        .map(|c| g.get(c, spot.1 + 1).map_or('.', |(ch, _)| ch))
        .collect()
}

#[test]
fn a_crowded_full_fleet_keeps_every_spot_whatever_counts_it_has() {
    for step in 1..=12 {
        let boxes: Vec<LabelAnchor> = (0..12).map(|i| at(4 + i * step, 10 + i % 2)).collect();
        let fleet = |agents: &str| -> Vec<Vec<Seg>> {
            (0..12)
                .map(|i| {
                    let tone = if i % 3 == 0 { Tone::Alert } else { Tone::Text };
                    label(&format!("ship-{i:02}"), " permission 12m", tone, agents)
                })
                .collect()
        };
        let mut before = TextGrid::new(MIN_COLS, MIN_ROWS);
        let bare = place_labels(&mut before, &boxes, &fleet(""), (1, 1), None);
        let mut after = TextGrid::new(MIN_COLS, MIN_ROWS);
        let crewed = place_labels(&mut after, &boxes, &fleet("12 agents"), (1, 1), None);
        assert_eq!(crewed, bare, "step {step}: a count moved a label");
        // The last label is drawn over every other: its second line is whole to the cell.
        assert_eq!(second(&after, crewed[11], 18), "permission 12m · …");
        assert_eq!(second(&before, bare[11], 14), "permission 12m");
    }
}
