//! Tests that ship labels hang at their own spots, over each other where fleets crowd the
//! anchorage, and that the selection marker cuts none of them.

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
fn limited_ships_in_the_anchorage_hang_their_labels_at_their_own_spots() {
    for k in [1, 2] {
        for n in 3..=8 {
            let v = limited_fleet(n);
            let (placed, drawn) = reference(&mut Harbour::default(), &v, k);
            let pic = View::new(k);
            let cell = (2 * k, 4 * k);
            let boxes: Vec<LabelAnchor> = placed
                .iter()
                .zip(&drawn)
                .map(|(p, d)| anchor(p, d, &pic, cell, marker_rows(k)))
                .collect();
            let labels: Vec<Vec<Seg>> = placed
                .iter()
                .map(|p| ship_label(&v.ships[p.ship_idx], NOW_MS, LocalTime::utc()))
                .collect();
            let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
            let at = place_labels(&mut g, &boxes, &labels, cell, Some(0));
            assert_eq!(at.len(), n, "k={k} n={n}: every label is drawn");
            for i in 0..n {
                let mut alone = TextGrid::new(MIN_COLS, MIN_ROWS);
                let own = place_labels(&mut alone, &boxes[i..=i], &labels[i..=i], cell, None);
                assert_eq!(own, vec![at[i]], "k={k} n={n}: label {i} moved");
            }
            // The label the selection keeps on top is whole, over any other.
            let (col, row) = at[0];
            let name = plain(&labels[0][..1]);
            let shown = row_text(&g, col, row, name.chars().count());
            assert_eq!(shown, name, "k={k} n={n}: {shown:?} at {col},{row}");
            let whole = plain(&labels[0]);
            assert!(
                row_text(&g, col, row, whole.chars().count()) == whole
                    || row_text(&g, col, row + 1, 6) == "limit.",
                "k={k} n={n}: the figure is on the first line or the second"
            );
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
    let corner = |p: &Placed| {
        if v.ships[p.ship_idx].id == "s2" {
            (100, 80)
        } else {
            (96, 76)
        }
    };
    let boxes: Vec<LabelAnchor> = placed
        .iter()
        .map(|p| LabelAnchor {
            left: corner(p).0 + 2,
            below: corner(p).1,
            room: None,
        })
        .collect();
    let (x0, waterline) = corner(
        &placed[placed
            .iter()
            .position(|p| v.ships[p.ship_idx].id == "s2")
            .unwrap_or(0)],
    );
    let body = Rect {
        x0,
        y0: 40,
        x1: x0 + 60,
        y1: waterline,
    };
    let marker = Marker::round(body, 1, (cell.1, 36 * cell.1));
    let (g, _) = label_grid(
        &input(&v, Some("s2")),
        Some("s2"),
        &refs,
        &boxes,
        (false, &nowhere()),
        Some(marker),
        (&View::sized(MIN_COLS, MIN_ROWS), cell, (MIN_COLS, MIN_ROWS)),
    );
    let blocked = plain(&ship_label(&v.ships[0], NOW_MS, LocalTime::utc()));
    let whole =
        (1..MIN_ROWS - 3).any(|r| row_text(&g, 0, r, usize::from(MIN_COLS)).contains(&blocked));
    assert!(whole, "the blocked label {blocked:?} is cut");
    let reserved = marker.cells(cell, (MIN_COLS, MIN_ROWS));
    assert!(reserved.len() >= 8, "{reserved:?}");
    // A reserved cell holds a letter of the label only where the label already was.
    let letters: Vec<_> = reserved
        .iter()
        .filter(|&&(col, row)| g.get(col, row).map(|c| c.0) != Some(RESERVED))
        .collect();
    assert!(!letters.is_empty(), "the label covers a bracket's cell");
    assert!(letters.iter().all(|&&(_, row)| row == 20), "{letters:?}");
    assert!(reserved.len() - letters.len() >= 4, "{reserved:?}");
}
