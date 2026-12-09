//! Tests that a full harbour stays readable: with twelve ships in any mix of areas, at both
//! pixel sizes, no label is drawn over a ship.

use super::*;
use crate::bench::full::full_fleet;

/// The animation clock at which every ship of a twelve-ship fleet lies in its slot: four calls
/// of three routes each set all twelve off, and the longest voyage is well under this.
const SETTLED: u64 = 40_000;

/// Twelve ships of one activity, named like real projects so their labels are full length.
fn twelve(activity: &Activity) -> Vec<Session> {
    (0..12)
        .map(|i| session(&format!("s{i}"), &format!("project-{i}"), activity.clone()))
        .collect()
}

/// The fleets that fill each area: the bench fleet, a full anchorage of the longest labels, a
/// full fishing ground, and a full pier with the four ships left over out fishing.
fn fleets() -> Vec<(&'static str, FleetView)> {
    let limited = Activity::Limited {
        resets_at_s: NOW_MS / 1000 + 3600,
        since_ms: NOW_MS,
    };
    let mut pier = twelve(&blocked(30));
    for s in &mut pier[8..] {
        s.activity = Activity::Working;
    }
    vec![
        ("bench", full_fleet(NOW_MS, true)),
        ("anchorage", view(twelve(&limited))),
        ("fishing", view(twelve(&Activity::Working))),
        ("pier", view(pier)),
    ]
}

/// Every ship's box and where `place_labels` puts each label, with the label's length in cells,
/// once all twelve ships lie in their slots.
fn laid_out(v: &FleetView, k: i32) -> (Vec<LabelBox>, Vec<(u16, u16, u16)>) {
    let mut harbour = Harbour::default();
    for t in [0, 200, 400, 600, 800] {
        ship_draws(v, &mut harbour, t);
    }
    let placed = ship_draws(v, &mut harbour, SETTLED).placed;
    assert_eq!(placed.len(), 12, "every ship has a slot");
    let sprites: Vec<_> = placed.iter().map(|p| p.draw.clone()).collect();
    let drawn = Scene::new(k)
        .paint(&SceneInput {
            t_ms: SETTLED,
            ships: &sprites,
            spotlight: None,
            alarm: false,
            ice: 0,
        })
        .1;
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
    let mut grid = TextGrid::new(COLS, ROWS);
    let at = place_labels(&mut grid, &boxes, &labels, (2 * k, 4 * k), None);
    let spans = at
        .iter()
        .filter_map(|at| {
            let &(col, row) = at.as_ref()?;
            let len = (col..COLS)
                .take_while(|&c| grid.get(c, row).is_some())
                .count();
            Some((col, row, u16::try_from(len).unwrap_or(u16::MAX)))
        })
        .collect();
    (boxes, spans)
}

/// Whether a label of `len` cells at (`col`, `row`) covers any pixel of the ship box `b`.
fn covers(b: &LabelBox, (col, row, len): (u16, u16, u16), k: i32) -> bool {
    let (cw, ch) = (2 * k, 4 * k);
    let (x0, x1) = (i32::from(col) * cw, i32::from(col + len) * cw - 1);
    let (y0, y1) = (i32::from(row) * ch, i32::from(row) * ch + ch - 1);
    x0 <= b.x1 && b.x0 <= x1 && y0 <= b.waterline && b.top <= y1
}

#[test]
fn no_label_is_drawn_over_a_ship_with_twelve_in_the_harbour() {
    for k in [1, 2] {
        for (name, v) in fleets() {
            let (boxes, spans) = laid_out(&v, k);
            assert_eq!(spans.len(), 12, "{name} k={k}: every label is drawn");
            for (i, b) in boxes.iter().enumerate() {
                for &span in &spans {
                    assert!(
                        !covers(b, span, k),
                        "{name} k={k}: a label at {span:?} covers ship {i} {b:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_label_covers_a_box_it_shares_a_pixel_with_and_not_one_beside_it() {
    let b = LabelBox {
        x0: 10,
        top: 8,
        x1: 20,
        waterline: 15,
        above: false,
    };
    // Cells are 2 x 4 pixels at k = 1: row 3 is pixels 12 to 15, row 4 is 16 to 19.
    assert!(covers(&b, (5, 3, 1), 1));
    assert!(!covers(&b, (5, 4, 1), 1));
    assert!(covers(&b, (0, 2, 6), 1));
    assert!(!covers(&b, (0, 2, 5), 1));
    assert!(!covers(&b, (11, 3, 4), 1));
    assert!(covers(&b, (10, 3, 4), 1));
    assert!(!covers(&b, (0, 1, 50), 1));
    // At k = 2 a cell is 4 x 8: row 1 is pixels 8 to 15.
    assert!(covers(&b, (2, 1, 1), 2));
    assert!(!covers(&b, (6, 1, 1), 2));
}

#[test]
fn every_blocked_label_still_says_what_it_waits_for_with_eight_at_the_piers() {
    for k in [1, 2] {
        let (name, v) = fleets().pop().unwrap();
        assert_eq!(name, "pier");
        let (_, spans) = laid_out(&v, k);
        // "project-N question 30s" is at least 22 cells; a name alone is at most 10.
        let whole = spans.iter().filter(|s| s.2 >= 22).count();
        assert_eq!(whole, 8, "k={k}: {spans:?}");
    }
}
