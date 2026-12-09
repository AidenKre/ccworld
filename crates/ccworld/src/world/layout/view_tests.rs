use super::{ANCHORAGE, Area, FISHING, Layout, PIER, ROWS, Spread, last_slot, slot_at};
use crate::world::fixed::fx;
use crate::world::geo::{CX, View};
use crate::world::route::SeaGrid;

/// Window sizes in cells, from the smallest the harbour fills.
const SIZES: [(u16, u16); 6] = [
    (136, 40),
    (137, 41),
    (136, 60),
    (204, 60),
    (272, 80),
    (400, 120),
];

fn spread(cols: u16, rows: u16) -> Spread {
    Spread::of(&View::sized(cols, rows))
}

#[test]
fn the_spread_of_the_smallest_window_is_nothing_and_every_slot_is_where_it_was() {
    let none = spread(136, 40);
    assert_eq!(none, Spread::default());
    for (area, all) in [
        (Area::Fishing, &FISHING[..]),
        (Area::Anchorage, &ANCHORAGE[..]),
        (Area::Pier, &PIER[..]),
    ] {
        for (i, s) in all.iter().enumerate() {
            assert_eq!(slot_at(area, i, &none), *s, "{area:?} {i}");
        }
        assert_eq!(last_slot(area, &none), all[all.len() - 1]);
    }
}

#[test]
fn the_extra_water_of_a_204_by_60_window_is_131_wide_and_75_above_and_79_below() {
    let s = spread(204, 60);
    // 68 more pixels each side at 133 / 256 pixels a unit; 39 and 41 more rows of sea.
    assert_eq!((s.ex / 256, s.ey_up / 256, s.ey_down / 256), (130, 75, 78));
    assert!(s.ex % 256 != 0 || s.ey_up % 256 != 0 || s.ey_down % 256 != 0);
}

#[test]
fn a_taller_or_wider_window_never_has_less_spread() {
    let mut last = Spread::default();
    for (cols, rows) in [
        (136, 40),
        (137, 41),
        (160, 48),
        (204, 60),
        (272, 80),
        (400, 120),
    ] {
        let s = spread(cols, rows);
        assert!(s.ex >= last.ex && s.ey_up >= last.ey_up && s.ey_down >= last.ey_down);
        assert!(s.ex >= 0 && s.ey_up >= 0 && s.ey_down >= 0);
        last = s;
    }
    let wide = spread(272, 40);
    assert!(
        wide.ex > 0 && wide.ey_up == 0 && wide.ey_down == 0,
        "width alone"
    );
    let tall = spread(136, 80);
    assert!(
        tall.ex == 0 && tall.ey_up > 0 && tall.ey_down > 0,
        "height alone"
    );
}

#[test]
fn fishing_slots_move_out_by_half_the_extra_and_the_others_stay() {
    for (cols, rows) in [(204, 60), (272, 80), (400, 120)] {
        let s = spread(cols, rows);
        for (i, base) in FISHING.iter().enumerate() {
            let moved = slot_at(Area::Fishing, i, &s);
            let dx = if base.x < CX { -s.ex / 2 } else { s.ex / 2 };
            let dy = match base.row {
                r if r == fx(ROWS[0]) => -s.ey_up / 2,
                r if r == fx(ROWS[3]) => s.ey_down / 2,
                _ => 0,
            };
            assert_eq!(
                (moved.x, moved.y),
                (base.x + dx, base.y + dy),
                "{cols}x{rows} {i}"
            );
            assert_eq!(
                (moved.mirror, moved.label_above, moved.row),
                (base.mirror, base.label_above, base.row)
            );
            assert!(dx != 0, "every fishing slot moves sideways");
        }
        for (i, base) in PIER.iter().enumerate() {
            assert_eq!(slot_at(Area::Pier, i, &s), *base);
        }
        for (i, base) in ANCHORAGE.iter().enumerate() {
            assert_eq!(slot_at(Area::Anchorage, i, &s), *base);
        }
        assert_eq!(last_slot(Area::Pier, &s), PIER[PIER.len() - 1]);
        assert_eq!(last_slot(Area::Fishing, &s), slot_at(Area::Fishing, 11, &s));
    }
}

#[test]
fn the_north_and_south_fishing_rows_move_apart_and_the_middle_ones_do_not() {
    let s = spread(272, 80);
    let moved = |i: usize| slot_at(Area::Fishing, i, &s).y - FISHING[i].y;
    assert!(moved(4) < 0 && moved(6) < 0, "north goes up");
    assert!(moved(1) > 0 && moved(3) > 0, "south goes down");
    assert_eq!((moved(0), moved(2)), (0, 0), "the middle rows stay");
}

#[test]
fn every_fishing_slot_is_open_water_and_in_the_picture_at_every_size() {
    let mut sizes = SIZES.to_vec();
    sizes.extend(
        (136..=420)
            .step_by(41)
            .flat_map(|c| (40..=130).step_by(30).map(move |r| (c, r))),
    );
    for (cols, rows) in sizes {
        let (view, s) = (View::sized(cols, rows), spread(cols, rows));
        let grid = SeaGrid::for_view(&view);
        for i in 0..FISHING.len() {
            let slot = slot_at(Area::Fishing, i, &s);
            assert!(
                grid.open(slot.x, slot.y),
                "{cols}x{rows} slot {i} is closed"
            );
            let (px, py) = view.to_screen(slot.x, slot.y);
            let (hull, deck) = (view.len(fx(18), 1), view.len(fx(60), 1));
            assert!(
                px - hull >= 0 && px + hull < view.w,
                "{cols}x{rows} slot {i} x {px}"
            );
            assert!(
                py - deck >= 0 && py + deck / 2 < view.h,
                "{cols}x{rows} slot {i} y {py}"
            );
        }
    }
}

#[test]
fn a_ship_keeps_its_slot_number_when_the_window_changes() {
    let ships = [
        ("a", Some(Area::Fishing)),
        ("b", Some(Area::Fishing)),
        ("c", Some(Area::Pier)),
    ];
    let mut layout = Layout::new();
    let before = layout.place(&ships);
    layout.set_spread(spread(272, 80));
    let after = layout.place(&ships);
    let s = spread(272, 80);
    assert_eq!(after[0], Some(slot_at(Area::Fishing, 0, &s)));
    assert_eq!(after[1], Some(slot_at(Area::Fishing, 1, &s)));
    assert_eq!(after[2], before[2], "the berth stays");
    assert_ne!(after[0], before[0]);
    layout.set_spread(Spread::default());
    assert_eq!(layout.place(&ships), before, "and back again");
}
