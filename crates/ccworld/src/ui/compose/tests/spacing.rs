//! Tests that a full harbour stays readable: with twelve ships in any mix of areas, at both
//! pixel sizes, every ship label hangs at the spot its own ship gives it, with or without the
//! keeper's label on the island, which no ship label cuts.

use super::*;
use crate::bench::full::full_fleet;
use crate::ui::compose::island;
use crate::ui::labels::place_labels;
use crate::world::layout::{FISHING_PITCH, PITCH};
use crate::world::ship::Rig;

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

/// What `laid_out` found: the anchor of each ship's label, where each label is and how many
/// cells its first line takes (the keeper's label last), the lighthouse's box and the grid.
struct Laid {
    /// One per ship.
    anchors: Vec<LabelAnchor>,
    /// (col, row, cells of the first line) of each ship's label, then the keeper's.
    spans: Vec<(u16, u16, u16)>,
    /// Where each ship's label went with all the others drawn.
    crowd: Vec<(u16, u16)>,
    /// What each ship's label says on its second line, with the label alone on the grid.
    seconds: Vec<String>,
    /// The lighthouse's box as (x0, top, x1, waterline).
    tower: (i32, i32, i32, i32),
    /// The text layer.
    grid: TextGrid,
}

/// Where `place_labels` puts each label of `v` once all twelve ships lie in their slots at pixel
/// multiplier `k`. A view with a keeper has a thirteenth span: the keeper's label, which goes on
/// the island after the ships' labels, as `label_grid` puts it.
fn laid_out(v: &FleetView, k: i32) -> Laid {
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
    let cell = (2 * k, 4 * k);
    let anchors: Vec<LabelAnchor> = placed
        .iter()
        .zip(&drawn)
        .map(|(p, d)| anchor(p, d, scene.view(), cell, marker_rows(k)))
        .collect();
    let labels: Vec<Vec<Seg>> = placed
        .iter()
        .map(|p| ship_label(&v.ships[p.ship_idx], NOW_MS, LocalTime::utc()))
        .collect();
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    let at = place_labels(&mut grid, &anchors, &labels, cell, None);
    // The cells of a label's first line, found with the label alone on the grid.
    let first_line = |i: usize| {
        let mut alone = TextGrid::new(MIN_COLS, MIN_ROWS);
        let (col, row) = place_labels(&mut alone, &anchors[i..=i], &labels[i..=i], cell, None)[0];
        let len = (col..MIN_COLS)
            .take_while(|&c| alone.get(c, row).is_some())
            .count();
        (col, row, u16::try_from(len).unwrap_or(u16::MAX))
    };
    let mut spans: Vec<(u16, u16, u16)> = (0..at.len()).map(first_line).collect();
    let seconds: Vec<String> = (0..at.len())
        .map(|i| {
            let mut alone = TextGrid::new(MIN_COLS, MIN_ROWS);
            let (col, row) =
                place_labels(&mut alone, &anchors[i..=i], &labels[i..=i], cell, None)[0];
            (col..MIN_COLS)
                .map_while(|c| alone.get(c, row + 1).map(|cell| cell.0))
                .collect()
        })
        .collect();
    if let Some(keeper) = &v.keeper {
        let label = keeper_label(keeper, NOW_MS, LocalTime::utc());
        let room = keeper_room(&label);
        let lit = Marker::round(
            lighthouse_body(scene.view(), scene.lamp()),
            k,
            marker_rows(k),
        );
        let clear = lit.cells(cell, (MIN_COLS, MIN_ROWS));
        spans.push(island::put(
            &mut grid,
            scene.view(),
            &label,
            room,
            cell,
            &clear,
        ));
    }
    let tower = tower_box(scene.view(), scene.lamp());
    Laid {
        anchors,
        spans,
        crowd: at,
        seconds,
        tower,
        grid,
    }
}

#[test]
fn every_label_of_twelve_ships_hangs_where_it_would_alone() {
    for k in [1, 2] {
        for (name, v) in fleets() {
            let cell = (2 * k, 4 * k);
            let laid = laid_out(&v, k);
            assert_eq!(laid.spans.len(), 12, "{name} k={k}: every label is drawn");
            for (i, a) in laid.anchors.iter().enumerate() {
                let (col, row, len) = laid.spans[i];
                assert_eq!(laid.crowd[i], (col, row), "{name} k={k}: ship {i} moved");
                let wished = a.below.div_euclid(cell.1) + 1;
                // The spot is the anchor's, but for the edge of the grid above the panel.
                let hung = i32::from(row) == wished || i32::from(row) >= 35;
                assert!(
                    hung,
                    "{name} k={k}: ship {i} at {col},{row}, wished {wished}"
                );
                assert!(
                    len > 0 && row >= 1,
                    "{name} k={k}: ship {i} has no first line"
                );
            }
        }
    }
}

#[test]
fn a_ship_at_the_gray_dock_hangs_its_label_from_its_slot_and_any_other_from_its_sprite() {
    let pic = View::new(1);
    let drawn = DrawnShip {
        x0: 100,
        top: 40,
        x1: 130,
        waterline: 80,
        spot: (116, 76),
        body: Rect {
            x0: 104,
            y0: 40,
            x1: 126,
            y1: 80,
        },
        bare: Rect {
            x0: 104,
            y0: 40,
            x1: 126,
            y1: 80,
        },
    };
    let (placed, _) = reference(&mut Harbour::default(), &two(), 1);
    let free = Placed {
        pitch: None,
        ..placed[0].clone()
    };
    let docked = Placed {
        pitch: Some(PITCH),
        ..placed[0].clone()
    };
    let foot = Marker::round(drawn.body, 1, marker_rows(1)).outer.y1;
    let a = anchor(&free, &drawn, &pic, (2, 4), marker_rows(1));
    assert_eq!((a.left, a.below, a.room), (102, foot, None));
    let room = pic.len(fx(PITCH), 1);
    let a = anchor(&docked, &drawn, &pic, (2, 4), marker_rows(1));
    assert_eq!(
        (a.left, a.below, a.room),
        (116 - room / 2, foot, Some(room))
    );
    assert_eq!(room, 21, "41 world units at the smallest zoom");
    assert_eq!(foot, 83, "three pixels under the body's last row");
    let pic = View::new(2);
    let a = anchor(&docked, &drawn, &pic, (4, 8), marker_rows(2));
    assert_eq!(a.room, Some(43), "41 world units at the larger zoom");
}

/// The anchor of a ship drawn from `draw` alone in a scene at `k`, hung as a free ship.
fn free_anchor(draw: &ShipDraw, k: i32) -> LabelAnchor {
    let (placed, _) = reference(&mut Harbour::default(), &two(), 1);
    let free = Placed {
        pitch: None,
        draw: draw.clone(),
        ..placed[0].clone()
    };
    let drawn = Scene::new(k)
        .paint(&SceneInput {
            t_ms: T0,
            ships: std::slice::from_ref(draw),
            spotlight: None,
            alarm: false,
            ice: 0,
        })
        .1;
    anchor(
        &free,
        &drawn[0],
        &View::new(k),
        (2 * k, 4 * k),
        marker_rows(k),
    )
}

#[test]
fn a_ship_that_turns_round_keeps_its_label_where_it_was() {
    let (placed, _) = reference(&mut Harbour::default(), &two(), 1);
    for k in [1, 2] {
        for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
            let mut draw = placed[0].draw.clone();
            draw.look.rig = rig;
            draw.mirror = false;
            let facing_right = free_anchor(&draw, k);
            draw.mirror = true;
            let facing_left = free_anchor(&draw, k);
            assert_eq!(facing_right, facing_left, "{rig:?} at k={k}");
        }
    }
}

#[test]
fn a_ship_that_goes_cold_keeps_its_label_where_it_was() {
    let (placed, _) = reference(&mut Harbour::default(), &two(), 1);
    for k in [1, 2] {
        for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
            let mut draw = placed[0].draw.clone();
            draw.look.rig = rig;
            draw.fx.cold = 0;
            let warm = free_anchor(&draw, k);
            for cold in [1, 90, 256] {
                draw.fx.cold = cold;
                assert_eq!(warm, free_anchor(&draw, k), "{rig:?} at k={k}, cold {cold}");
            }
        }
    }
}

#[test]
fn every_blocked_label_still_says_what_it_waits_for_with_eight_at_the_piers() {
    for k in [1, 2] {
        let (name, v) = fleets().pop().unwrap();
        assert_eq!(name, "pier");
        let laid = laid_out(&v, k);
        // "project-N question 30s" is 22 cells or more, over the cap of 18 and the 9 of a row
        // of slots: the name keeps the first line and the reason, whole, the second.
        let asks = laid.seconds.iter().filter(|s| *s == "question 30s").count();
        assert_eq!(asks, 8, "k={k}: {:?}", laid.seconds);
        let cut = laid.seconds.iter().filter(|s| s.ends_with('…')).count();
        assert_eq!(cut, 0, "k={k}: {:?}", laid.seconds);
        // The ships out fishing have a pitch of their own, and the eight blocked ones are those
        // that do not.
        let fishing = Some(View::new(k).len(fx(FISHING_PITCH), 1));
        let names = laid
            .spans
            .iter()
            .zip(&laid.anchors)
            .filter(|(s, a)| a.room != fishing && s.2 <= 10)
            .count();
        assert_eq!(names, 8, "k={k}: {:?}", laid.spans);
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
    let said = |laid: &Laid| laid.spans.iter().take(12).copied().collect::<Vec<_>>();
    for k in [1, 2] {
        for (name, v) in fleets() {
            let bare = laid_out(&v, k);
            for doing in [Activity::Working, asks.clone()] {
                let keeper = session("k", "keeper", doing);
                let whole: usize = keeper_label(&keeper, NOW_MS, LocalTime::utc())
                    .iter()
                    .map(|(text, _)| text.chars().count())
                    .sum();
                let kept = FleetView {
                    keeper: Some(keeper),
                    ..v.clone()
                };
                let laid = laid_out(&kept, k);
                assert_eq!(laid.spans.len(), 13, "{name} k={k}");
                // The keeper's label stays where the island is, over whatever lies there, and
                // the ship labels hang as they did without it.
                assert_eq!(said(&laid), said(&bare), "{name} k={k}");
                assert_eq!(laid.crowd, bare.crowd, "{name} k={k}");
                assert_eq!(usize::from(laid.spans[12].2), whole, "{name} k={k}");
                let label = keeper_label(kept.keeper.as_ref().unwrap(), NOW_MS, LocalTime::utc());
                let room = u16::try_from(keeper_room(&label)).unwrap();
                let spot = island::spot(&View::new(k), room, (2 * k, 4 * k), MIN_COLS);
                // One row under the island's middle, clear of the lighthouse's bottom brackets.
                let (col, row, len) = laid.spans[12];
                assert_eq!((col, row), (spot.0, spot.1 + 1), "{name} k={k}");
                // Under the tower's foot, so never over the lamp.
                let (top, foot) = (i32::from(row) * 4 * k, laid.tower.3);
                assert!(top > foot, "{name} k={k}: {:?}", laid.spans[12]);
                // Drawn after the ships' labels, so none of them cuts it.
                let shown: String = (col..col + len)
                    .map(|c| laid.grid.get(c, row).map_or('.', |cell| cell.0))
                    .collect();
                assert_eq!(shown, plain(&label), "{name} k={k}");
            }
        }
    }
}

/// The screen as composed, not only the layout above: in the bench harbour, while its ships sail
/// in and once they lie berthed round the island, the words stand whole on the same cells in
/// the middle of the island, under the tower.
#[test]
fn the_composed_full_harbour_keeps_the_keepers_words_whole_on_the_island() {
    let busy = Session {
        tokens_per_min: 420,
        ..session("k", "keeper", Activity::Working)
    };
    let v = FleetView {
        keeper: Some(busy),
        ..full_fleet(NOW_MS, true)
    };
    let laid = laid_out(&v, 1);
    let mut composer = Composer::new();
    let frames = [0, 200, 400, 600, 800, SETTLED].map(|t_ms| {
        let at = ComposeInput {
            t_ms,
            ..input(&v, None)
        };
        composer.compose(&at, 136, 40)
    });
    let (col, row, _) = laid.spans[12];
    assert_eq!((col, row), (61, 22));
    for (i, frame) in frames.iter().enumerate() {
        let shown: String = text(frame, row).chars().skip(col.into()).take(14).collect();
        assert_eq!(shown, "keeper 420/min", "frame {i} at {col},{row}");
    }
    // The tower's box is 66 to 70, rows 13 to 20; the words are centred under it.
    assert_eq!((laid.tower.0 / 2, laid.tower.2 / 2), (66, 70));
    assert_eq!(laid.tower.3 / 4, 20);
}
