//! Tests of the label of a sailing ship lying over others: a moored ship's label stays whole,
//! the selected one is on top, and a passing label shortens no name.

use super::*;

const COLS: u16 = 80;

fn words(parts: &[(&str, Tone)]) -> Vec<Seg> {
    parts.iter().map(|&(s, t)| (s.to_string(), t)).collect()
}

/// The spot of a slot `room` pixels wide at cell (`col`, `row`), at one pixel a cell.
fn at(col: i32, row: i32, room: Option<i32>) -> LabelSpot {
    let anchor = LabelAnchor {
        left: col,
        below: row - 1,
        room,
    };
    spot_of(&anchor, (1, 1), (COLS, 40))
}

fn row(g: &TextGrid, row: u16) -> String {
    (0..g.cols())
        .map(|c| g.get(c, row).map_or(' ', |(ch, _)| ch))
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn drawn(spots: &mut [LabelSpot], labels: &[Vec<Seg>], top: Option<usize>) -> TextGrid {
    widen(spots, labels, COLS, &[], None);
    let mut g = TextGrid::new(COLS, 40);
    place_spots(&mut g, spots, labels, top);
    g
}

#[test]
fn a_moored_label_stays_whole_under_a_sailing_one() {
    // Both of the sailing label's lines cross a line of the moored one, from either side.
    let moored = words(&[("moored-ship", Tone::Text), (" permission 2m", Tone::Alert)]);
    let sailing = words(&[
        ("sailing-ship", Tone::Text),
        (" permission 9m", Tone::Alert),
    ]);
    let labels = [moored, sailing];
    for (col, line) in [(4, 10), (10, 10), (14, 10), (10, 9), (10, 11)] {
        let mut alone = [at(10, 10, Some(16))];
        let want = drawn(&mut alone, &labels[..1], None);
        let mut spots = [at(10, 10, Some(16)), at(col, line, Some(16)).sailing(true)];
        let g = drawn(&mut spots, &labels, None);
        for (c, r, ch, tone) in want.cells() {
            assert_eq!(
                g.get(c, r),
                Some((ch, tone)),
                "({c},{r}) from ({col},{line})"
            );
        }
    }
}

#[test]
fn a_figure_is_not_cut_short_for_a_sailing_name() {
    let labels = [
        words(&[("moored-ship", Tone::Text), (" 2.1k t/min", Tone::Dim)]),
        words(&[("sailing", Tone::Text), (" done", Tone::Good)]),
    ];
    let mut spots = [at(10, 10, Some(13)), at(16, 11, None).sailing(true)];
    let g = drawn(&mut spots, &labels, None);
    assert!(row(&g, 11).contains("2.1k t/min"), "{:?}", row(&g, 11));
}

#[test]
fn a_sailing_label_that_is_selected_is_on_top() {
    let labels = [
        words(&[("moored-ship", Tone::Text)]),
        words(&[("chosen", Tone::Text)]),
    ];
    let mut spots = [at(10, 10, None), at(12, 10, None).sailing(true)];
    let under = drawn(&mut spots, &labels, None);
    assert_eq!(row(&under, 10).trim_start(), "moored-ship");
    let over = drawn(&mut spots, &labels, Some(1));
    assert_eq!(row(&over, 10).trim_start(), "mochosenhip");
}

#[test]
fn a_passing_label_shortens_no_widened_name() {
    let long = "a-moored-ship-with-a-long-name";
    let labels = [
        words(&[(long, Tone::Text)]),
        words(&[("passer", Tone::Text)]),
    ];
    for col in [2, 14, 24, 35, 60] {
        let mut spots = [at(10, 10, Some(12)), at(col, 10, None).sailing(true)];
        let g = drawn(&mut spots, &labels, None);
        assert_eq!(row(&g, 10).get(10..10 + long.len()), Some(long), "at {col}");
    }
}

#[test]
fn a_sailing_label_keeps_its_whole_name_past_a_moored_one() {
    let labels = [
        words(&[("still", Tone::Text)]),
        words(&[("a-long-sailing-name", Tone::Text)]),
    ];
    let mut spots = [at(30, 10, None), at(10, 10, Some(12)).sailing(true)];
    let g = drawn(&mut spots, &labels, None);
    assert_eq!(row(&g, 10).trim_start(), "a-long-sailing-name still");
}

#[test]
fn of_two_sailing_labels_on_one_spot_the_one_with_a_state_is_on_top() {
    let labels = [
        words(&[("srv 2", Tone::Text), (" done 1s", Tone::Good)]),
        words(&[("?", Tone::Text)]),
    ];
    for order in [[0, 1], [1, 0]] {
        let mut spots = [at(10, 10, Some(10)).sailing(true); 2];
        let labels = order.map(|i| labels[i].clone());
        let g = drawn(&mut spots, &labels, None);
        assert_eq!(row(&g, 10).trim_start(), "srv 2", "{order:?}");
        assert_eq!(row(&g, 11).trim_start(), "done 1s", "{order:?}");
    }
}
