//! Tests that ship labels never share a cell, for fleets whose long labels crowd the anchorage.

use super::*;

/// A fleet of limited ships, whose labels are the longest ("name limit · resets 13:05").
fn limited_fleet(n: usize) -> FleetView {
    let limited = Activity::Limited {
        resets_at_s: NOW_MS / 1000 + 3600,
        since_ms: NOW_MS,
    };
    view(
        (0..n)
            .map(|i| session(&format!("s{i}"), &format!("ship{i}"), limited.clone()))
            .collect(),
    )
}

/// The cells of `row` from `col`, `len` of them, with `.` for an empty one.
fn row_text(g: &TextGrid, col: u16, row: u16, len: usize) -> String {
    (col..col + u16::try_from(len).unwrap_or(0))
        .map(|c| g.get(c, row).map_or('.', |(ch, _)| ch))
        .collect()
}

#[test]
fn limited_ships_in_the_anchorage_keep_their_labels_apart() {
    for k in [1, 2] {
        for n in 3..=8 {
            let v = limited_fleet(n);
            let (placed, drawn) = reference(&mut Harbour::default(), &v, k);
            let boxes: Vec<LabelBox> = placed
                .iter()
                .zip(&drawn)
                .map(|(p, d)| LabelBox {
                    x0: d.x0,
                    top: d.top,
                    x1: d.x1,
                    waterline: d.waterline,
                    above: p.label_above,
                })
                .collect();
            let labels: Vec<Vec<Seg>> = placed
                .iter()
                .map(|p| ship_label(&v.ships[p.ship_idx], NOW_MS, &utc))
                .collect();
            let mut g = TextGrid::new(COLS, ROWS);
            let at = place_labels(&mut g, &boxes, &labels, (2 * k, 4 * k), Some(0));
            assert!(at[0].is_some(), "k={k} n={n}: the kept label is drawn");
            for (segs, at) in labels.iter().zip(&at) {
                let Some(&(col, row)) = at.as_ref() else {
                    continue;
                };
                let shown = row_text(&g, col, row, plain(segs).chars().count());
                let name = plain(&segs[..1]);
                assert!(
                    shown == plain(segs) || shown.starts_with(&name),
                    "k={k} n={n}: {shown:?} at {col},{row}"
                );
                if col > 0 {
                    assert_eq!(row_text(&g, col - 1, row, 1), ".", "k={k} n={n}: no gap");
                }
            }
        }
    }
}
