use super::{ANCHORAGE, Area, FISHING, Layout, PIER, Spread, fishing_slots, full_move, last_slot};
use crate::world::geo::View;
use crate::world::route::{SeaGrid, open_at};

fn spread(cols: u16, rows: u16) -> Spread {
    Spread::of(&View::sized(cols, rows))
}

/// Sizes where the unshortened move put a fishing slot on land, a skerry or an islet.
const WAS_CLOSED: [(u16, u16); 9] = [
    (136, 44),
    (136, 50),
    (150, 50),
    (160, 45),
    (170, 48),
    (200, 50),
    (204, 50),
    (155, 60),
    (150, 100),
];

#[test]
fn the_slots_of_the_smallest_window_are_the_old_ones() {
    let small = View::new(1);
    assert_eq!(spread(136, 40), Spread::default());
    assert_eq!(fishing_slots(&small), FISHING);
    assert_eq!(last_slot(Area::Fishing, &small), FISHING[11]);
    assert_eq!(last_slot(Area::Anchorage, &small), ANCHORAGE[11]);
    assert_eq!(last_slot(Area::Pier, &small), PIER[7]);
}

#[test]
fn the_extra_water_of_a_204_by_60_window_is_131_wide_and_75_above_and_79_below() {
    let s = spread(204, 60);
    // 68 more pixels each side at 133 / 256 pixels a unit; 39 and 41 more rows of sea.
    assert_eq!((s.ex / 256, s.ey_up / 256, s.ey_down / 256), (130, 75, 78));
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
fn fishing_slots_move_out_along_their_move_and_keep_everything_else() {
    for (cols, rows) in [(204, 60), (272, 80), (400, 120)] {
        let (view, s) = (View::sized(cols, rows), spread(cols, rows));
        let slots = fishing_slots(&view);
        let mut full = 0;
        for (i, (got, base)) in slots.iter().zip(&FISHING).enumerate() {
            let (dx, dy) = full_move(base, &s);
            let (mx, my) = (got.x - base.x, got.y - base.y);
            assert!(
                mx.abs() <= dx.abs() && (mx > 0) == (dx > 0) || mx == 0,
                "{cols}x{rows} {i} x"
            );
            assert!(
                my.abs() <= dy.abs() && (my > 0) == (dy > 0) || my == 0,
                "{cols}x{rows} {i} y"
            );
            assert_eq!(
                (got.mirror, got.label_above, got.row),
                (base.mirror, base.label_above, base.row)
            );
            full += usize::from((mx, my) == (dx, dy));
        }
        assert!(
            full >= 6,
            "{cols}x{rows}: only {full} slots moved the whole way"
        );
        assert_eq!(last_slot(Area::Fishing, &view), slots[11]);
        assert_eq!(last_slot(Area::Pier, &view), PIER[7]);
        assert_eq!(last_slot(Area::Anchorage, &view), ANCHORAGE[11]);
    }
}

#[test]
fn the_north_and_south_rows_move_apart_and_the_middle_ones_do_not() {
    let view = View::sized(272, 80);
    let slots = fishing_slots(&view);
    let moved = |i: usize| slots[i].y - FISHING[i].y;
    assert!(moved(4) < 0 && moved(6) < 0, "north goes up");
    assert!(moved(1) > 0 || moved(3) > 0, "south goes down");
    assert_eq!((moved(0), moved(2)), (0, 0), "the middle rows stay");
}

/// Asserts every fishing slot of `cols` x `rows` is open water for a hull and in the picture.
fn assert_slots_open(cols: u16, rows: u16) {
    let view = View::sized(cols, rows);
    for (i, slot) in fishing_slots(&view).iter().enumerate() {
        assert!(
            open_at(&view, slot.x, slot.y),
            "{cols}x{rows} slot {i} is closed"
        );
        let (px, py) = view.to_screen(slot.x, slot.y);
        let (hull, deck) = (view.len(18 * 256, 1), view.len(60 * 256, 1));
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

#[test]
fn every_fishing_slot_is_open_water_at_the_sizes_that_were_closed() {
    for (cols, rows) in WAS_CLOSED {
        assert_slots_open(cols, rows);
        let view = View::sized(cols, rows);
        let grid = SeaGrid::for_view(&view);
        for (i, s) in fishing_slots(&view).iter().enumerate() {
            assert!(
                grid.open(s.x, s.y),
                "{cols}x{rows} slot {i} on the real grid"
            );
        }
    }
}

#[test]
fn open_at_agrees_with_the_grid_for_the_whole_move_of_every_slot() {
    let mut closed = 0;
    for (cols, rows) in [(136, 44), (150, 50), (204, 50), (204, 60), (272, 80)] {
        let view = View::sized(cols, rows);
        let (grid, s) = (SeaGrid::for_view(&view), spread(cols, rows));
        for base in &FISHING {
            let (dx, dy) = full_move(base, &s);
            for k in 0..=4 {
                let (x, y) = (base.x + dx * k / 4, base.y + dy * k / 4);
                assert_eq!(open_at(&view, x, y), grid.open(x, y), "{cols}x{rows}");
                closed += usize::from(!grid.open(x, y));
            }
        }
    }
    assert!(closed > 0, "the unshortened moves do land on closed water");
}

#[test]
fn every_fishing_slot_is_open_water_in_every_width_and_fourth_height_up_to_420_by_130() {
    for cols in 136..=420 {
        for rows in (40..=130).step_by(4) {
            assert_slots_open(cols, rows);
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
    let big = View::sized(272, 80);
    layout.set_view(&big);
    let after = layout.place(&ships);
    let slots = fishing_slots(&big);
    assert_eq!(after[0], Some(slots[0]));
    assert_eq!(after[1], Some(slots[1]));
    assert_eq!(after[2], before[2], "the berth stays");
    assert_ne!(after[0], before[0]);
    layout.set_view(&View::new(1));
    assert_eq!(layout.place(&ships), before, "and back again");
}
