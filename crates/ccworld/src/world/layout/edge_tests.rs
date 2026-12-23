//! The working ships of a big window (issue #280): six of them hold one slot of every side and
//! row, and in a window bigger than 136 x 40 the one nearer the side edge, close to it, with the
//! next six well inside them. The north and south rows lie close to the sea's top and bottom
//! with nothing cut off, the columns move apart as the window widens and the middle rows keep
//! their share of the sea as it grows taller.

use super::{
    EDGE_ROOM, FISHING, ROWS, SOUTH_FISHING, Slot, Spread, fishing_slots, full_move, slot,
};
use crate::world::dory::{DoryPhase, FLEET_DORIES, MAX_DORIES, Water, dory_rest_points};
use crate::world::effects::ShipFx;
use crate::world::extent::{Rect, ship_reach};
use crate::world::fixed::{Fx, fx};
use crate::world::fleet_draw::ShipDraw;
use crate::world::geo::{CX, View};
use crate::world::scene::{Scene, SceneInput};
use crate::world::ship::{Rig, Sails, ShipLook};

/// Every width from 136 to 420 and every fourth height from 40 to 130, then three far bigger
/// windows up to the largest supported, 4000 x 1000.
fn sweep() -> Vec<(u16, u16)> {
    let mut sizes: Vec<(u16, u16)> = (136..=420)
        .flat_map(|c| (40..=130).step_by(4).map(move |r| (c, r)))
        .collect();
    sizes.extend([(600, 200), (1000, 300), (4000, 1000)]);
    sizes
}

/// A working ship of `rig` at `slot` with its first `dories` dories out.
fn working(key: u64, slot: &Slot, rig: Rig, dories: usize) -> ShipDraw {
    let mut fx = ShipFx::default();
    fx.crew.phases[..dories].fill(DoryPhase::Out);
    let look = ShipLook {
        rig,
        sails: Sails::Set,
        ports_lit: 0,
        ports_red: false,
        flag: None,
        masthead: None,
        seed: key,
    };
    ShipDraw {
        look,
        x: slot.x,
        y: slot.y,
        mirror: slot.mirror,
        wake: false,
        cable: false,
        phase: 0,
        key,
        fx,
    }
}

/// The reach of every ship of `draws` in `view`, painted in one scene, and the top row of its
/// sprite.
fn reaches(view: View, draws: &[ShipDraw]) -> Vec<(Rect, i32)> {
    let mut scene = Scene::for_view(view);
    let (_, painted) = scene.paint(&SceneInput {
        t_ms: 0,
        ships: draws,
        spotlight: None,
        alarm: false,
        ice: 0,
    });
    draws
        .iter()
        .zip(&painted)
        .map(|(d, w)| (ship_reach(&view, scene.water(), d, w, &[]), w.top))
        .collect()
}

/// The box of the largest ship with the fleet's dories all out, from its waterline's middle,
/// the same box with every dory aboard, and the top of its sprite from there, measured on the
/// slots of a 272 x 80 window: the most that a working ship covers on either side.
fn reach() -> (Rect, Rect, i32) {
    let view = View::sized(272, 80);
    let slots = fishing_slots(&view);
    let with = |dories: usize| -> Vec<ShipDraw> {
        (0_u64..)
            .zip(&slots)
            .map(|(key, s)| working(key, s, Rig::Ship, dories))
            .collect()
    };
    let (out, aboard) = (with(FLEET_DORIES), with(0));
    let zero = Rect {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };
    let (mut most, mut bare) = (zero, zero);
    let mut top = 0;
    let from = |d: &ShipDraw, r: Rect| {
        let (px, py) = view.to_screen(d.x, d.y);
        Rect {
            x0: r.x0 - px,
            y0: r.y0 - py,
            x1: r.x1 - px,
            y1: r.y1 - py,
        }
    };
    for (d, (r, sprite_top)) in out.iter().zip(reaches(view, &out)) {
        most = most.union(from(d, r));
        top = top.min(sprite_top - view.to_screen(d.x, d.y).1);
    }
    for (d, (r, _)) in aboard.iter().zip(reaches(view, &aboard)) {
        bare = bare.union(from(d, r));
    }
    (most, bare, top)
}

#[test]
fn the_sixth_working_ship_takes_the_north_row_on_the_west_side() {
    assert_eq!(FISHING[5], slot(-36, ROWS[0], false, true));
    assert_eq!(
        FISHING[6],
        Slot {
            y: fx(160),
            ..slot(-86, ROWS[3], false, false)
        }
    );
    assert_eq!(fishing_slots(&View::sized(136, 40)), FISHING);
}

#[test]
fn up_to_six_working_ships_never_lie_side_by_side_at_any_size() {
    for (cols, rows) in sweep() {
        let got = fishing_slots(&View::sized(cols, rows));
        for (i, a) in got[..6].iter().enumerate() {
            for b in &got[i + 1..6] {
                assert!(
                    a.row != b.row || (a.x < CX) != (b.x < CX),
                    "{cols}x{rows}: {a:?} beside {b:?}"
                );
            }
        }
    }
}

/// How far `s` lies inside the nearer side edge of `view`, in world units.
fn from_side(view: &View, s: &Slot) -> Fx {
    let (left, right) = (view.to_world(0, 0).0, view.to_world(view.w, 0).0);
    (s.x - left).min(right - s.x)
}

/// The other number of `i`'s side and row in `slots`.
fn partner(slots: &[Slot; 12], i: usize) -> Option<&Slot> {
    let s = &slots[i];
    slots
        .iter()
        .enumerate()
        .find(|&(j, o)| j != i && o.row == s.row && (o.x < CX) == (s.x < CX))
        .map(|(_, o)| o)
}

#[test]
fn the_first_six_lie_close_to_the_side_edges_with_nothing_cut_off() {
    let (most, aboard, _) = reach();
    // The fleet's six dories reach 52 world units out and their glow a little more.
    assert!(most.x0 <= -32 && most.x1 >= 30, "{most:?}");
    assert!(aboard.x0 > most.x0 && aboard.x1 < most.x1, "{aboard:?}");
    let small = View::sized(136, 40);
    let base = from_side(&small, &FISHING[6]);
    assert_eq!(base / 256, 39, "the outer column at 136 x 40");
    assert_eq!(
        from_side(&small, &FISHING[0]) / 256,
        89,
        "the first six at 136 x 40"
    );
    let mut whole = 0;
    for (cols, rows) in sweep() {
        let view = View::sized(cols, rows);
        let s = Spread::of(&view);
        let got = fishing_slots(&view);
        for (i, slot) in got.iter().enumerate() {
            let at = format!("{cols}x{rows} slot {i}");
            let (px, py) = view.to_screen(slot.x, slot.y);
            // No ship is cut off at any slot. Its dories go wherever the picture has room for
            // them, on its inner side when the edge leaves none on the other, so where they lie
            // depends on the window: they are checked where they are drawn, in
            // `no_working_ship_or_its_dories_is_cut_off_at_the_sides`.
            assert!(
                px + aboard.x0 >= 0 && px + aboard.x1 < view.w,
                "{at}: x {px} cut off"
            );
            assert!(
                py + most.y0 >= view.hz && py + most.y1 <= view.bottom,
                "{at}: y {py} cut off"
            );
            // A label takes the cell row under the waterline, and a second one below it; neither
            // may reach the top bar or the four rows of the panel.
            let label = py / 4 + 1;
            assert!(
                (1..=i32::from(rows) - 5).contains(&label),
                "{at}: label row {label}"
            );
            if i >= 6 || (cols, rows) == (136, 40) {
                continue;
            }
            let room = from_side(&view, slot);
            let other = partner(&got, i).map_or(0, |o| from_side(&view, o));
            assert!(
                room < other,
                "{at}: {} from the edge, the other {}",
                room / 256,
                other / 256
            );
            // It moves out only once it would lie `EDGE_ROOM` inside the edge, never in.
            let want = (base + s.ex).min(fx(EDGE_ROOM).max(base));
            if (room - want).abs() <= 256 {
                whole += 1;
            } else {
                assert!(cols <= 181, "{at}: {} from the edge", room / 256);
            }
        }
    }
    assert!(whole > 6 * sweep().len() * 9 / 10, "{whole} whole moves");
}

#[test]
fn the_first_six_lie_this_far_inside_the_side_edges() {
    for ((cols, rows), want) in [
        ((136, 40), 89),
        ((136, 80), 39),
        ((137, 40), 41),
        ((160, 50), 68),
        ((200, 60), 68),
        ((272, 80), 68),
        ((400, 120), 68),
        ((4000, 1000), 68),
    ] {
        let view = View::sized(cols, rows);
        let got: Vec<Fx> = fishing_slots(&view)[..6]
            .iter()
            .map(|s| from_side(&view, s) / 256)
            .collect();
        assert_eq!(got, [want; 6], "{cols}x{rows}");
    }
}

#[test]
fn the_next_six_lie_well_inside_the_first_six_in_a_wide_window() {
    let apart = |cols: u16, rows: u16| {
        let view = View::sized(cols, rows);
        let got = fishing_slots(&view);
        (6..12)
            .map(|i| {
                let inner = from_side(&view, &got[i]);
                let first = (0..6).find(|&j| partner(&got, i) == Some(&got[j]));
                inner - first.map_or(inner, |j| from_side(&view, &got[j]))
            })
            .min()
            .unwrap_or(0)
    };
    assert_eq!(apart(136, 40), -fx(50), "the first six inside at 136 x 40");
    assert!(
        apart(272, 80) >= fx(160),
        "272 x 80: {}",
        apart(272, 80) / 256
    );
    assert!(
        apart(400, 120) >= fx(280),
        "400 x 120: {}",
        apart(400, 120) / 256
    );
    for cols in 210..=420 {
        for rows in [60, 80, 120] {
            // Twice the 50 units between the columns at 136 x 40.
            let gap = apart(cols, rows);
            assert!(gap >= fx(100), "{cols}x{rows}: {}", gap / 256);
        }
    }
}

/// How far the north row lies below the sea's top and the south row above its bottom.
fn from_top_and_bottom(view: &View, slots: &[Slot; 12]) -> (Fx, Fx) {
    let (top, bottom) = (
        view.to_world(0, view.hz + 2).1,
        view.to_world(0, view.bottom - 2).1,
    );
    (slots[5].y - top, bottom - slots[6].y)
}

#[test]
fn the_north_and_south_rows_lie_close_to_the_top_and_bottom_of_the_sea() {
    let small = View::sized(136, 40);
    let (top0, bottom0) = from_top_and_bottom(&small, &FISHING);
    assert_eq!((top0 / 256, bottom0 / 256), (42, 41));
    let mut whole = 0;
    for (cols, rows) in sweep() {
        let view = View::sized(cols, rows);
        let got = fishing_slots(&view);
        let s = Spread::of(&view);
        let (top, bottom) = from_top_and_bottom(&view, &got);
        // At 136 x 40, and where there is no more sea below, the south row lies above its line.
        let south0 = if s.ey_down > 0 {
            bottom0 - fx(ROWS[3] - SOUTH_FISHING)
        } else {
            bottom0
        };
        let at = format!("{cols}x{rows}");
        let down_whole = |i: usize| got[i].y - FISHING[i].y == full_move(&FISHING[i], &s).1;
        // The inner and outer slot of a row move down together; both are checked.
        if down_whole(5) && down_whole(11) {
            assert!((top - top0).abs() <= 256, "{at}: north {} down", top / 256);
            whole += 1;
        } else {
            assert!(rows <= 64, "{at}: north shortened");
        }
        if down_whole(6) && down_whole(1) {
            assert!(
                (bottom - south0).abs() <= 256,
                "{at}: south {}",
                bottom / 256
            );
            whole += 1;
        } else {
            assert!(rows <= 64, "{at}: south shortened");
        }
    }
    assert!(whole > 2 * sweep().len() * 9 / 10, "{whole} whole moves");
}

#[test]
fn the_columns_of_a_side_and_row_move_apart_as_the_window_widens() {
    for rows in [80, 100, 130] {
        let mut last: Option<[Fx; 6]> = None;
        for cols in 136..=420 {
            let got = fishing_slots(&View::sized(cols, rows));
            let gaps: Vec<Fx> = got[..6]
                .iter()
                .map(|inner| {
                    let outer = got[6..]
                        .iter()
                        .find(|o| o.row == inner.row && (o.x < CX) == (inner.x < CX));
                    outer.map_or(0, |o| (o.x - inner.x).abs())
                })
                .collect();
            let gaps: [Fx; 6] = gaps.try_into().unwrap_or([0; 6]);
            assert!(gaps.iter().all(|&g| g >= fx(50)), "{cols}x{rows}: {gaps:?}");
            if let Some(before) = last {
                assert!(
                    gaps.iter().zip(&before).all(|(now, then)| now >= then),
                    "{cols}x{rows}: {gaps:?} after {before:?}"
                );
            }
            last = Some(gaps);
        }
        let wide = last.unwrap_or([0; 6]);
        assert!(
            wide.iter().all(|&g| g > fx(150)),
            "420 x {rows}: {wide:?} apart"
        );
    }
}

#[test]
fn the_middle_rows_move_in_step_with_a_taller_window() {
    let middle_at = |rows: u16| {
        let got = fishing_slots(&View::sized(272, rows));
        // The south row's line, on which a ship lies only where the islets leave room.
        let line = fx(ROWS[3]) + Spread::of(&View::sized(272, rows)).ey_down;
        let (north, middle, south) = (got[4].y, got[0].y, line);
        assert_eq!(got[2].y, middle, "x {rows}: both sides together");
        let share = i64::from(middle - north) * 156 * 256 / i64::from(south - north);
        assert!((share - 48 * 256).abs() <= 256, "x {rows}: {}", share / 256);
        middle
    };
    let heights: Vec<Fx> = (40..=200).map(middle_at).collect();
    assert_eq!(heights[0], FISHING[0].y);
    // The sea grows about as much above the island as below it, so the middle row, nearer
    // the north row than the south, goes up.
    for (rows, pair) in (40..).zip(heights.windows(9)) {
        assert!(pair[8] < pair[0], "x {rows} to x {}", rows + 8);
    }
}

/// Asserts that no working ship of `view` is cut off at the sides with every dory out and that
/// every dory has a place; returns how many ships it checked.
fn cut_off_ships_checked(view: View) -> usize {
    let mut checked = 0;
    // The water is the view's alone, so one serves all three rigs.
    let water = Water::for_view(&view);
    for rig in [Rig::Ship, Rig::Brig, Rig::Sloop] {
        // The most dories a ship can have, every ship at once.
        let draws: Vec<ShipDraw> = (0_u64..)
            .zip(&fishing_slots(&view))
            .map(|(key, s)| working(key, s, rig, MAX_DORIES))
            .collect();
        for ((i, d), (r, _)) in draws.iter().enumerate().zip(reaches(view, &draws)) {
            let at = format!("{}x{} k{} slot {i} {rig:?}", view.w, view.h, view.k);
            assert!(r.x0 >= 0 && r.x1 < view.w, "{at}: {r:?} cut off");
            let placed = dory_rest_points(&view, &water, d).len();
            assert_eq!(placed, MAX_DORIES, "{at}: dories with a place");
            checked += 1;
        }
    }
    checked
}

#[test]
fn no_working_ship_or_its_dories_is_cut_off_at_the_sides() {
    let views = [
        View::new(1),
        View::new(2),
        View::sized(137, 40),
        View::sized(137, 43),
        View::sized(140, 60),
        View::sized(150, 40),
        View::sized(160, 50),
        View::sized(168, 80),
        View::sized(181, 60),
        View::sized(200, 130),
        View::sized(272, 80),
        View::sized(273, 81),
        View::sized(400, 130),
        View::sized(500, 200),
    ];
    // One thread to a window: the four biggest windows alone take most of the time of the rest.
    let checked: usize = std::thread::scope(|scope| {
        let jobs: Vec<_> = views
            .into_iter()
            .map(|view| scope.spawn(move || cut_off_ships_checked(view)))
            .collect();
        jobs.into_iter()
            .map(|j| j.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .sum()
    });
    assert_eq!(checked, 14 * 3 * 12);
}
