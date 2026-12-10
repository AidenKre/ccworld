//! Tests that a full harbour stays readable: with twelve ships in any mix of areas, at both
//! pixel sizes, no ship label is drawn over a ship or the lighthouse, with or without the
//! keeper's label on the island.

use super::*;
use crate::bench::full::full_fleet;
use crate::ui::compose::island;
use crate::ui::labels::{Marks, place_labels_marked};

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

/// Both docks full, ships waiting in the anchorage for them, and some at sea: four done ships on
/// the calm dock, two blocked on the wharves, three anchored and two more blocked waiting, and
/// one working. The labels of the calm dock lie where the wharves' rigging stands over them.
fn docks() -> FleetView {
    let mut ships = twelve(&Activity::Done { since_ms: NOW_MS });
    let at = |ships: &mut [Session], from: usize, to: usize, activity: Activity| {
        for s in &mut ships[from..to] {
            s.activity = activity.clone();
        }
    };
    at(&mut ships, 4, 6, blocked(30));
    at(&mut ships, 6, 9, Activity::Anchored { since_ms: NOW_MS });
    at(&mut ships, 9, 11, blocked(40));
    at(&mut ships, 11, 12, Activity::Working);
    view(ships)
}

/// Every ship's box and where `place_labels` puts each label, with the label's length in cells,
/// once all twelve ships lie in their slots. A view with a keeper has a thirteenth of each, last:
/// the lighthouse's box and the keeper's label, which goes on the island first, as `label_grid`
/// puts it.
fn laid_out(v: &FleetView, k: i32) -> (Vec<LabelBox>, Vec<(u16, u16, u16)>) {
    let mut harbour = Harbour::default();
    for t in [0, 200, 400, 600, 800] {
        ship_draws(v, &mut harbour, t);
    }
    let placed = ship_draws(v, &mut harbour, SETTLED).placed;
    assert_eq!(placed.len(), 12, "every ship has a slot");
    let sprites: Vec<_> = placed.iter().map(|p| p.draw.clone()).collect();
    let mut scene = Scene::new(k);
    let drawn = scene
        .paint(&SceneInput {
            t_ms: SETTLED,
            ships: &sprites,
            spotlight: None,
            alarm: false,
            ice: 0,
        })
        .1;
    let mut boxes: Vec<LabelBox> = placed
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
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    let named = v.keeper.as_ref().map(|keeper| {
        let label = keeper_label(keeper, NOW_MS, &utc);
        let lit = Marker::round(
            lighthouse_body(scene.view(), scene.lamp()),
            k,
            marker_rows(k),
        );
        let clear = lit.cells((2 * k, 4 * k), (MIN_COLS, MIN_ROWS));
        island::put(&mut grid, scene.view(), &label, (2 * k, 4 * k), &clear)
    });
    if named.is_some() {
        boxes.push(light_box(scene.view(), scene.lamp()));
    }
    let at = place_labels_marked(&mut grid, &boxes, &labels, (2 * k, 4 * k), Marks::default());
    let spans = at
        .iter()
        .filter_map(|at| {
            let &(col, row) = at.as_ref()?;
            let len = (col..MIN_COLS)
                .take_while(|&c| grid.get(c, row).is_some())
                .count();
            Some((col, row, u16::try_from(len).unwrap_or(u16::MAX)))
        })
        .chain(named)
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
    let mut all = fleets();
    all.push(("docks", docks()));
    for k in [1, 2] {
        for (name, v) in all.clone() {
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

#[test]
fn a_running_keeper_takes_nothing_from_the_labels_of_a_full_harbour() {
    let asks = Activity::Blocked {
        reason: BlockReason::Permission {
            tool: "SendMessage".into(),
        },
        since_ms: NOW_MS - 120_000,
    };
    let said = |spans: &[(u16, u16, u16)]| spans.iter().take(12).map(|s| s.2).collect::<Vec<_>>();
    for k in [1, 2] {
        for (name, v) in fleets() {
            let (_, bare) = laid_out(&v, k);
            for doing in [Activity::Working, asks.clone()] {
                let keeper = session("k", "keeper", doing);
                let whole: usize = keeper_label(&keeper, NOW_MS, &utc)
                    .iter()
                    .map(|(text, _)| text.chars().count())
                    .sum();
                let kept = FleetView {
                    keeper: Some(keeper),
                    ..v.clone()
                };
                let (boxes, spans) = laid_out(&kept, k);
                assert_eq!((boxes.len(), spans.len()), (13, 13), "{name} k={k}");
                // The keeper's label stays where the island is, over whatever lies there; the
                // ship labels keep off every ship and the lighthouse as before.
                for (i, b) in boxes.iter().enumerate() {
                    for &span in &spans[..12] {
                        assert!(
                            !covers(b, span, k),
                            "{name} k={k}: a label at {span:?} covers box {i} {b:?}"
                        );
                    }
                }
                assert_eq!(said(&spans), said(&bare), "{name} k={k}");
                assert_eq!(usize::from(spans[12].2), whole, "{name} k={k}");
                let len = spans[12].2;
                let spot = island::spot(&View::new(k), len, (2 * k, 4 * k), MIN_COLS);
                // One row under the island's middle, clear of the lighthouse's bottom brackets.
                assert_eq!(
                    (spans[12].0, spans[12].1),
                    (spot.0, spot.1 + 1),
                    "{name} k={k}"
                );
                // Under the tower's foot, so never over the lamp.
                let (top, foot) = (i32::from(spans[12].1) * 4 * k, boxes[12].waterline);
                assert!(top > foot, "{name} k={k}: {:?}", spans[12]);
            }
        }
    }
}

/// The screen as composed, not only the layout above: in the bench harbour, while its ships sail
/// in and once they lie berthed round the island, the words stand whole on the same cells in
/// the middle of the island, under the tower.
#[test]
fn the_composed_full_harbour_keeps_the_keepers_words_whole_on_the_island() {
    let v = FleetView {
        keeper: Some(session("k", "keeper", Activity::Working)),
        ..full_fleet(NOW_MS, true)
    };
    let (boxes, spans) = laid_out(&v, 1);
    let mut composer = Composer::new();
    let frames = [0, 200, 400, 600, 800, SETTLED].map(|t_ms| {
        let at = ComposeInput {
            t_ms,
            ..input(&v, None)
        };
        composer.compose(&at, 136, 40)
    });
    let (col, row, _) = spans[12];
    assert_eq!((col, row), (62, 22));
    for (i, frame) in frames.iter().enumerate() {
        let shown: String = text(frame, row).chars().skip(col.into()).take(14).collect();
        assert_eq!(shown, "keeper working", "frame {i} at {col},{row}");
    }
    // The tower's box is 66 to 70, rows 13 to 20; the words are centred under it.
    assert_eq!((boxes[12].x0 / 2, boxes[12].x1 / 2), (66, 70));
    assert_eq!(boxes[12].waterline / 4, 20);
}
