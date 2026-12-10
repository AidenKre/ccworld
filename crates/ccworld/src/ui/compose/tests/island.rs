//! Tests for the keeper's label in the composed window: on the middle of the island at the
//! smallest window and the two the owner looks at, on the same cells while ships sail, clear of
//! every ship label and under every selection marker, and gone with the keeper.

use super::*;
use crate::ui::labels::RESERVED;

/// Ships anchored above the lighthouse, four berthed round the island, one at sea, and the
/// keeper working.
fn harbour() -> FleetView {
    let anchored = || Activity::Anchored {
        since_ms: NOW_MS - 600_000,
    };
    let mut v = view(vec![
        session("n1", "north-west", anchored()),
        session("s1", "south-east", anchored()),
        session("n2", "north-east", anchored()),
        session("p1", "api", blocked(40)),
        session("p2", "web", blocked(40)),
        session("p3", "docs", blocked(40)),
        session("p4", "cli", blocked(40)),
        session("f1", "fisher", Activity::Working),
    ]);
    v.keeper = Some(session("k", "keeper", Activity::Working));
    v
}

/// The composer and the frames of `v` at `size` from the first frame to `T0`, as the window
/// shows them while the ships sail in and once they lie in their slots.
fn sail_in(v: &FleetView, selected: Option<&str>, size: (u16, u16)) -> (Composer, Vec<Frame>) {
    let mut c = Composer::new();
    let frames = (0..=T0 / 200)
        .map(|i| {
            let at = ComposeInput {
                t_ms: i * 200,
                ..input(v, selected)
            };
            c.compose(&at, size.0, size.1)
        })
        .collect();
    (c, frames)
}

/// The `len` chars of row `row` of `f` from column `col`.
fn cells(f: &Frame, col: u16, row: u16, len: usize) -> String {
    text(f, row).chars().skip(col.into()).take(len).collect()
}

#[test]
fn the_keepers_label_is_on_the_middle_of_the_island_while_ships_sail_and_lie_round_it() {
    let v = harbour();
    for (size, (col, row)) in [((136, 40), (62, 21)), ((272, 80), (130, 40))] {
        let (_, frames) = sail_in(&v, None, size);
        for (i, f) in frames.iter().enumerate() {
            assert_eq!(
                cells(f, col, row, 14),
                "keeper working",
                "{size:?} frame {i}"
            );
        }
        let last = frames.last().unwrap();
        // One row up is the tower's foot, which holds no words.
        assert!(!text(last, row - 1).contains("keeper"), "{size:?}");
        let found: Vec<u16> = (0..size.1)
            .filter(|&r| text(last, r).contains("keeper working"))
            .collect();
        assert_eq!(found, [row], "{size:?}");
    }
}

#[test]
fn a_selected_berthed_ship_and_the_lighthouse_keep_their_markers_with_the_keeper_running() {
    let v = harbour();
    let (mut c, frames) = sail_in(&v, Some("p2"), (136, 40));
    let last = frames.last().unwrap();
    let ship = c.marker().expect("a marker round p2");
    assert_eq!(cells(last, 62, 21, 14), "keeper working");
    c.select_lighthouse(true);
    let lit = c.compose(&input(&v, None), 136, 40);
    let light = c.marker().expect("a marker round the lighthouse");
    assert_ne!(light, ship);
    assert_eq!(cells(&lit, 62, 21, 14), "keeper working");
}

#[test]
fn no_keeper_no_label_on_the_island() {
    let mut v = harbour();
    v.keeper = None;
    for size in [(136, 40), (272, 80)] {
        let (_, frames) = sail_in(&v, None, size);
        let last = frames.last().unwrap();
        assert!(
            !(0..size.1).any(|r| text(last, r).contains("keeper")),
            "{size:?}"
        );
    }
}

#[test]
fn a_long_label_at_the_smallest_window_is_whole_and_centred_on_the_island() {
    let limited = Activity::Limited {
        resets_at_s: NOW_MS / 1000 + 3600,
        since_ms: NOW_MS,
    };
    let v = FleetView {
        keeper: Some(Session {
            subagents: 3,
            ..session("k", "keeper", limited)
        }),
        ..harbour()
    };
    let words = plain(&keeper_label(v.keeper.as_ref().unwrap(), NOW_MS, &utc));
    let len = words.chars().count();
    assert!(len > 30, "{words}");
    let (_, frames) = sail_in(&v, None, (136, 40));
    let last = frames.last().unwrap();
    // The island's middle is pixel 137.5, so the words' middle is cell 68 or 69.
    let col = u16::try_from((137 - len) / 2 + 1).unwrap();
    assert_eq!(cells(last, col, 21, len), words);
}

/// A selection marker that falls on the label's row leaves the label whole and keeps the rest of
/// its cells, and a ship label that would cover the keeper's goes elsewhere.
#[test]
fn a_marker_on_the_keepers_row_is_kept_and_a_ship_label_moves_off_it() {
    let v = FleetView {
        keeper: Some(session("k", "keeper", Activity::Working)),
        ..view(vec![session("s1", "api", blocked(40))])
    };
    let (placed, _) = reference(&mut Harbour::default(), &v, 1);
    let refs: Vec<&Placed> = placed.iter().collect();
    // A box whose marker reaches row 21 and whose label would go right there.
    let b = LabelBox {
        x0: 130,
        top: 70,
        x1: 140,
        waterline: 84,
        above: false,
    };
    let pic = View::sized(MIN_COLS, MIN_ROWS);
    let light = LabelBox { above: true, ..b };
    let body = Rect {
        x0: b.x0,
        y0: b.top,
        x1: b.x1,
        y1: b.waterline,
    };
    let marker = Marker::round(body, 1, marker_rows(1));
    let (g, named) = label_grid(
        &input(&v, Some("s1")),
        Some("s1"),
        &refs,
        &[b],
        (&light, false),
        Some(marker),
        (&pic, (2, 4), (MIN_COLS, MIN_ROWS)),
    );
    assert_eq!(named, Some((62, 21, 14)));
    let kept = marker.cells((2, 4), (MIN_COLS, MIN_ROWS));
    assert!(
        kept.iter()
            .any(|&(col, row)| row == 21 && (62..76).contains(&col))
    );
    let words: String = (62..76)
        .filter_map(|col| g.get(col, 21).map(|c| c.0))
        .collect();
    assert_eq!(words, "keeper working");
    let off_name = |&&(col, row): &&(u16, u16)| row != 21 || !(62..76).contains(&col);
    assert!(kept.iter().filter(off_name).count() > 0);
    for &(col, row) in kept.iter().filter(off_name) {
        assert_eq!(g.get(col, row).map(|c| c.0), Some(RESERVED), "{col},{row}");
    }
    // The ship's label, beside its hull in row 22 when free, is not on the keeper's row.
    let label = plain(&ship_label(&v.ships[0], NOW_MS, &utc));
    let row_of = |r: u16| -> String {
        (0..MIN_COLS)
            .filter_map(|col| g.get(col, r).map(|c| c.0))
            .collect()
    };
    assert!(!row_of(21).contains(&label), "{}", row_of(21));
    assert!((1..36).any(|r| row_of(r).contains(&label)));
}
