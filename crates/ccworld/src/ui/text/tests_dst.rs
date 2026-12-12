//! Tests for reset times when the clocks change between now and the reset.

use super::*;

/// 2026-03-28 23:30 CET, the last half hour of a Saturday.
const SPRING_NOW_S: u64 = 1_774_737_000;
/// 2026-03-29 03:30 CEST, a Sunday; Berlin sprang forward at 01:00 UTC (`1_774_746_000`).
const SPRING_RESET_S: u64 = 1_774_747_800;
/// 2026-10-25 00:30 CEST, early on a Sunday.
const FALL_NOW_S: u64 = 1_792_881_000;
/// 2026-10-25 05:00 CET, the same Sunday; Berlin fell back at 01:00 UTC (`1_792_890_000`).
const FALL_RESET_S: u64 = 1_792_900_800;

fn berlin_spring(s: u64) -> i32 {
    if s >= 1_774_746_000 { 7200 } else { 3600 }
}

fn berlin_fall(s: u64) -> i32 {
    if s >= 1_792_890_000 { 3600 } else { 7200 }
}

#[test]
fn a_reset_after_spring_forward_names_its_weekday() {
    assert_eq!(
        reset_text(
            SPRING_RESET_S,
            SPRING_NOW_S,
            LocalTime::new(&berlin_spring, berlin_spring(SPRING_NOW_S))
        ),
        "resets Sun 03:30"
    );
}

#[test]
fn a_reset_after_fall_back_is_today_when_it_is() {
    assert_eq!(
        reset_text(
            FALL_RESET_S,
            FALL_NOW_S,
            LocalTime::new(&berlin_fall, berlin_fall(FALL_NOW_S))
        ),
        "resets 05:00"
    );
}
