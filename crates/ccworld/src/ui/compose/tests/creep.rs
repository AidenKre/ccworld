//! Tests for the ice growing in when the program opens: from nothing, to exactly the steady
//! picture, once, and never again for a resize or a changed setting.

use super::ice::{empty_at, shows_ice};
use super::picture::shown;
use super::*;
use crate::model::types::{Usage, UsageWindow};
use crate::world::ice::GROW_MS;

/// Milliseconds between the app's ticks.
const TICK_MS: u64 = 200;

/// A fleet of two ships with the 5-hour window `pct` used.
fn used(pct: u32) -> FleetView {
    let mut v = two();
    v.usage = Some(Usage {
        five_hour: Some(UsageWindow {
            used_pct: pct,
            resets_at_s: 1_700_010_000,
        }),
        seven_day: None,
    });
    v
}

/// The input at `t_ms` with the ice starting at `start` percent.
fn at(v: &FleetView, t_ms: u64, start: u8) -> ComposeInput<'_> {
    ComposeInput {
        t_ms,
        ice_start: start,
        sea_ice: SeaIce::FiveHour,
        ..input(v, None)
    }
}

/// Whether `a` and `b` draw the same picture: every octant cell shows the same eight colours (a
/// composer with history may remember another foreground for a plain space) and every other
/// cell is the same.
fn same_picture(a: &Frame, b: &Frame) -> bool {
    (0..40).all(|row| {
        (0..136).all(
            |col| match (shown(a.get(col, row)), shown(b.get(col, row))) {
                (Some(x), Some(y)) => x == y,
                _ => a.get(col, row) == b.get(col, row),
            },
        )
    })
}

/// The ticks of an opening: one every `TICK_MS`, from the clock's start to `to_ms`.
fn ticks(to_ms: u64) -> impl Iterator<Item = u64> {
    (0..=to_ms / TICK_MS).map(|i| i * TICK_MS)
}

#[test]
fn the_ice_starts_at_nothing_climbs_and_ends_at_what_the_usage_asks() {
    let v = used(99);
    let mut c = Composer::new().creeping();
    let shown: Vec<u16> = ticks(GROW_MS + 400)
        .map(|t| {
            c.compose(&at(&v, t, 0), 136, 40);
            c.ice_shown()
        })
        .collect();
    assert_eq!(shown[0], 0, "no ice on the first frame");
    assert_eq!(shown[..4], [0, 0, 99, 99]);
    assert!(shown.windows(2).all(|w| w[0] <= w[1]), "{shown:?}");
    assert_eq!(shown[19], 891, "a step short of the end");
    assert_eq!(shown[20..], [990, 990, 990], "then exactly what is asked");
}

#[test]
fn every_frame_is_the_picture_of_the_share_shown_and_the_last_is_todays_steady_one() {
    let v = empty_at(Some(99));
    let mut growing = Composer::new().creeping();
    let mut today = Composer::new();
    for t in ticks(GROW_MS + 400) {
        let f = growing.compose(&at(&v, t, 0), 136, 40);
        let share = growing.ice_shown();
        assert!(shows_ice(&f, share, t, share > 0), "{t} ms: share {share}");
        let steady = today.compose(&at(&v, t, 0), 136, 40);
        assert_eq!(
            same_picture(&f, &steady),
            t >= GROW_MS,
            "{t} ms: steady once grown"
        );
    }
}

#[test]
fn a_composer_that_is_not_creeping_shows_the_ice_at_once() {
    let v = used(99);
    let mut c = Composer::new();
    c.compose(&at(&v, 0, 0), 136, 40);
    assert_eq!(c.ice_shown(), 990);
}

#[test]
fn a_resize_does_not_start_the_growth_again() {
    let v = used(99);
    let mut c = Composer::new().creeping();
    for t in ticks(GROW_MS) {
        c.compose(&at(&v, t, 0), 136, 40);
    }
    c.compose(&at(&v, GROW_MS + 200, 0), 204, 60);
    assert_eq!(c.ice_shown(), 990, "a new size shows the ice already grown");
}

#[test]
fn a_resize_during_the_growth_carries_it_on_where_it_was() {
    let v = used(99);
    let mut c = Composer::new().creeping();
    for t in ticks(1_000) {
        c.compose(&at(&v, t, 0), 136, 40);
    }
    assert_eq!(c.ice_shown(), 198);
    c.compose(&at(&v, 1_200, 0), 204, 60);
    assert_eq!(c.ice_shown(), 297, "neither back to nothing nor at full");
}

#[test]
fn a_changed_setting_does_not_start_the_growth_again() {
    let v = used(99);
    let mut c = Composer::new().creeping();
    for t in ticks(GROW_MS) {
        c.compose(&at(&v, t, 98), 136, 40);
    }
    assert_eq!(c.ice_shown(), 500);
    c.compose(&at(&v, GROW_MS + 200, 0), 136, 40);
    assert_eq!(c.ice_shown(), 990, "a rise snaps, as it always did");
}

#[test]
fn a_setting_changed_during_the_growth_never_jumps_past_the_ramp() {
    let v = used(99);
    let mut c = Composer::new().creeping();
    for t in ticks(1_000) {
        c.compose(&at(&v, t, 98), 136, 40);
    }
    assert_eq!(c.ice_shown(), 100);
    c.compose(&at(&v, 1_200, 0), 136, 40);
    assert_eq!(
        c.ice_shown(),
        297,
        "the ramp to the largest share asked, not a jump to 990"
    );
}
