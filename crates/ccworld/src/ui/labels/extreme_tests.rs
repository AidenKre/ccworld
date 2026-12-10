//! Tests for label placement and the selection marker on boxes at the edge of the number range.

use super::*;
use crate::ui::marker::Marker;
use crate::world::extent::Rect;

fn seg(s: &str) -> Vec<Seg> {
    vec![(s.to_string(), Tone::Bright)]
}

fn text_at(g: &TextGrid, col: u16, row: u16, len: u16) -> String {
    (col..col + len)
        .map(|c| g.get(c, row).map_or('.', |(ch, _)| ch))
        .collect()
}

#[test]
fn a_label_for_an_extreme_box_lands_on_the_label_rows() {
    for (top, waterline, above) in [
        (i32::MIN, i32::MAX, false),
        (i32::MIN, i32::MAX, true),
        (i32::MAX, i32::MIN, false),
        (i32::MIN, i32::MIN, true),
    ] {
        let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
        let b = LabelBox {
            x0: i32::MAX,
            top,
            x1: i32::MAX,
            waterline,
            above,
        };
        let at = place_labels(&mut g, &[b], &[seg("far")], (1, 1), Some(0));
        let (col, row) = at[0].expect("the kept label is placed");
        assert!((1..=36).contains(&row), "{at:?}");
        assert_eq!(text_at(&g, col, row, 3), "far");
    }
}

#[test]
fn a_marker_round_an_extreme_box_reserves_only_cells_of_the_grid() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    let body = Rect {
        x0: i32::MAX,
        y0: i32::MIN,
        x1: i32::MAX,
        y1: i32::MAX,
    };
    let marker = Marker::round(body, 2, (i32::MIN, i32::MAX));
    marker.reserve(&mut g, (1, 1));
    assert!(g.cells().len() <= usize::from(MIN_COLS) * usize::from(MIN_ROWS));
    assert!(
        marker
            .cells((1, 1), (MIN_COLS, MIN_ROWS))
            .iter()
            .all(|&(c, r)| c < MIN_COLS && r < MIN_ROWS)
    );
}
