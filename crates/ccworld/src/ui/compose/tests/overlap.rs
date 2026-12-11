//! Tests that ship labels never share a cell, for fleets that crowd the anchorage.

use super::*;

/// A fleet of limited ships, whose labels are the longest the anchorage has: an anchored ship's
/// is its name alone, and a limited one's is "name limit".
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
                .map(|p| ship_label(&v.ships[p.ship_idx], NOW_MS))
                .collect();
            let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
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

#[test]
fn the_selection_marker_never_cuts_another_ships_label() {
    let v = two();
    let (placed, _) = reference(&mut Harbour::default(), &v, 1);
    let refs: Vec<&Placed> = placed.iter().collect();
    let cell = (2, 4);
    // The blocked ship's label wants the waterline row of the selected ship, at the column
    // of the selected ship's left bracket.
    let boxes: Vec<LabelBox> = placed
        .iter()
        .map(|p| {
            let (x0, waterline) = if v.ships[p.ship_idx].id == "s2" {
                (100, 80)
            } else {
                (96, 76)
            };
            LabelBox {
                x0,
                top: 40,
                x1: x0 + 60,
                waterline,
                above: false,
            }
        })
        .collect();
    let selected = &boxes[placed
        .iter()
        .position(|p| v.ships[p.ship_idx].id == "s2")
        .unwrap_or(0)];
    let body = Rect {
        x0: selected.x0,
        y0: selected.top,
        x1: selected.x1,
        y1: selected.waterline,
    };
    let marker = Marker::round(body, 1, (cell.1, 36 * cell.1));
    let (g, _) = label_grid(
        &input(&v, Some("s2")),
        Some("s2"),
        &refs,
        &boxes,
        (&boxes[0], false, &nowhere()),
        Some(marker),
        (&View::sized(MIN_COLS, MIN_ROWS), cell, (MIN_COLS, MIN_ROWS)),
    );
    let blocked = plain(&ship_label(&v.ships[0], NOW_MS));
    let whole =
        (1..MIN_ROWS - 3).any(|r| row_text(&g, 0, r, usize::from(MIN_COLS)).contains(&blocked));
    assert!(whole, "the blocked label {blocked:?} is cut");
    let reserved = marker.cells(cell, (MIN_COLS, MIN_ROWS));
    assert!(reserved.len() >= 8, "{reserved:?}");
    for (col, row) in reserved {
        assert_eq!(g.get(col, row).map(|c| c.0), Some(RESERVED), "{col},{row}");
    }
}
