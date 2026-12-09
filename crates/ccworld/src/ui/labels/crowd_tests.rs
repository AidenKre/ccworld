//! Tests for labels with an agent count when there is not room for all of every label.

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

/// A box whose label wants column `col` and row `row`, with one-pixel cells.
fn at(col: i32, row: i32) -> LabelBox {
    LabelBox {
        x0: col - 1,
        top: 0,
        x1: col + 20,
        waterline: row - 1,
        above: false,
    }
}

fn row_text(g: &TextGrid, row: u16) -> String {
    (0..MIN_COLS)
        .map(|c| g.get(c, row).map_or(' ', |(ch, _)| ch))
        .collect::<String>()
        .trim()
        .to_string()
}

/// A grid whose rows `FIRST_ROW` to `LAST_ROW` are all taken but for `free` cells of row 10
/// from column 9, which leaves a label at column 10 `free - 2` cells.
fn only(free: u16) -> TextGrid {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let full = "#".repeat(usize::from(MIN_COLS));
    for row in 1..=36 {
        g.put(0, row, &[(full.clone(), Tone::Quiet)]);
    }
    for col in 9..9 + free {
        let i = g.index(col, 10).expect("inside");
        g.cells[i] = None;
    }
    g
}

/// What of the label `api plan 5s · 2 agents` shows when it has `room` cells.
fn shown(room: u16) -> String {
    let mut g = only(room + 2);
    let labels = [label("api", " plan 5s", Tone::Alert, "2 agents")];
    place_labels(&mut g, &[at(10, 10)], &labels, (1, 1), None);
    row_text(&g, 10).trim_matches('#').trim().to_string()
}

#[test]
fn the_count_is_cut_first_and_the_reason_before_the_name() {
    // The whole label is 22 cells, 11 without the count, 3 for the name alone.
    assert_eq!(shown(22), "api plan 5s · 2 agents");
    assert_eq!(shown(21), "api plan 5s");
    assert_eq!(shown(11), "api plan 5s");
    assert_eq!(shown(10), "api");
    assert_eq!(shown(3), "api");
    assert_eq!(shown(2), "");
}

#[test]
fn the_kept_label_with_no_room_is_forced_without_its_count() {
    let mut g = only(0);
    let labels = [label("api", " plan 5s", Tone::Alert, "2 agents")];
    let spots = place_labels(&mut g, &[at(10, 10)], &labels, (1, 1), Some(0));
    assert_eq!(spots, [Some((10, 10))]);
    let row = row_text(&g, 10);
    assert!(row.contains("api plan 5s#"), "{row}");
    assert!(!row.contains("agent"), "{row}");
}

#[test]
fn blocked_and_failed_labels_with_a_count_are_still_placed_first() {
    let labels = [
        label("calm", " done 5m", Tone::Good, ""),
        label("bad", " error", Tone::Danger, "1 agent"),
        label("ask", " plan 5s", Tone::Alert, "2 agents"),
    ];
    let boxes = [at(10, 10), at(10, 10), at(10, 10)];
    let spots = place_labels(
        &mut TextGrid::new(MIN_COLS, MIN_ROWS),
        &boxes,
        &labels,
        (1, 1),
        None,
    );
    // Row 9 lies on the ships, so the calm one goes below the other two rather than above.
    assert_eq!(spots, [Some((10, 12)), Some((10, 11)), Some((10, 10))]);
}

/// The ship placed first could take the only room another has: its count gives way.
#[test]
fn a_count_never_costs_another_ship_its_figure() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let full = "#".repeat(usize::from(MIN_COLS));
    for row in (1..=36).filter(|&r| r != 10) {
        g.put(0, row, &[(full.clone(), Tone::Quiet)]);
    }
    let labels = [
        label("api", " plan 5s", Tone::Alert, "2 agents"),
        label("web", " done 5m", Tone::Good, ""),
    ];
    // "api plan 5s · 2 agents" from column 10 would run past column 24, where "web" starts.
    place_labels(&mut g, &[at(10, 10), at(24, 10)], &labels, (1, 1), None);
    assert_eq!(row_text(&g, 10), "api plan 5s   web done 5m");
}

/// With the count shown, "web" would still fit whole, but only one row down, on a third ship.
#[test]
fn a_count_never_pushes_another_label_onto_a_ship() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let full = "#".repeat(usize::from(MIN_COLS));
    for row in (1..=36).filter(|&r| r != 10 && r != 11) {
        g.put(0, row, &[(full.clone(), Tone::Quiet)]);
    }
    let third = LabelBox {
        x0: 0,
        top: 11,
        x1: i32::from(MIN_COLS),
        waterline: 11,
        above: false,
    };
    let labels = [
        label("api", " plan 5s", Tone::Alert, "2 agents"),
        label("web", " done 5m", Tone::Good, ""),
    ];
    let boxes = [at(10, 10), at(24, 10), third];
    place_labels(&mut g, &boxes, &labels, (1, 1), None);
    assert_eq!(row_text(&g, 10), "api plan 5s   web done 5m");
    assert_eq!(row_text(&g, 11), "");
}

#[test]
fn a_count_with_room_to_spare_stays_beside_one_that_gives_way() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let full = "#".repeat(usize::from(MIN_COLS));
    for row in (1..=36).filter(|&r| r != 10) {
        g.put(0, row, &[(full.clone(), Tone::Quiet)]);
    }
    let labels = [
        label("api", " plan 5s", Tone::Alert, "2 agents"),
        label("web", " done 5m", Tone::Good, "3 agents"),
    ];
    place_labels(&mut g, &[at(10, 10), at(24, 10)], &labels, (1, 1), None);
    assert_eq!(row_text(&g, 10), "api plan 5s   web done 5m · 3 agents");
}

/// How many segments of its name and figure each label of a placed fleet shows.
fn figures(g: &TextGrid, labels: &[Vec<Seg>], spots: &[Option<(u16, u16)>]) -> Vec<usize> {
    labels
        .iter()
        .zip(spots)
        .map(|(segs, spot)| {
            let Some((col, row)) = *spot else {
                return 0;
            };
            let text: String = (col..MIN_COLS)
                .map(|c| g.get(c, row).map_or(' ', |(ch, _)| ch))
                .collect();
            let both = format!("{}{}", segs[0].0, segs[1].0);
            if text.starts_with(&both) { 2 } else { 1 }
        })
        .collect()
}

#[test]
fn a_crowded_full_fleet_shows_every_name_and_figure_it_would_without_counts() {
    let mut counts_shown = 0;
    for step in 1..=12 {
        let boxes: Vec<LabelBox> = (0..12).map(|i| at(4 + i * step, 10 + i % 2)).collect();
        let fleet = |agents: &str| -> Vec<Vec<Seg>> {
            (0..12)
                .map(|i| {
                    let tone = if i % 3 == 0 { Tone::Alert } else { Tone::Text };
                    label(&format!("ship-{i:02}"), " permission 12m", tone, agents)
                })
                .collect()
        };
        let (bare, crewed) = (fleet(""), fleet("12 agents"));
        let mut before = TextGrid::new(MIN_COLS, MIN_ROWS);
        let spots = place_labels(&mut before, &boxes, &bare, (1, 1), None);
        let want = figures(&before, &bare, &spots);
        let mut after = TextGrid::new(MIN_COLS, MIN_ROWS);
        let spots = place_labels(&mut after, &boxes, &crewed, (1, 1), None);
        let got = figures(&after, &crewed, &spots);
        assert!(
            got.iter().zip(&want).all(|(g, w)| g >= w),
            "step {step}: {got:?} less than {want:?}"
        );
        counts_shown += (1..=36)
            .map(|r| row_text(&after, r).matches("12 agents").count())
            .sum::<usize>();
    }
    assert!(counts_shown > 60, "counts shown: {counts_shown}");
}
