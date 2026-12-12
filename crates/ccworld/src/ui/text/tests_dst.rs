//! Tests for the offset a reset time is written in, and for reset times when the clocks change
//! between now and the reset.

use super::*;
use crate::clock::Hours;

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
            LocalTime::new(
                &berlin_spring,
                berlin_spring(SPRING_NOW_S),
                Hours::TwentyFour
            )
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
            LocalTime::new(&berlin_fall, berlin_fall(FALL_NOW_S), Hours::TwentyFour)
        ),
        "resets 05:00"
    );
}

/// 2023-11-15 00:00:00 UTC, a Wednesday.
const DAY0: u64 = 1_700_006_400;
const AT_1305: u64 = DAY0 + 13 * 3600 + 300;

#[test]
fn reset_text_uses_offset_at_the_reset_instant() {
    let offset = |t: u64| if t == AT_1305 { 3600 } else { 0 };
    assert_eq!(
        reset_text(
            AT_1305,
            DAY0 + 3600,
            LocalTime::new(&offset, 0, Hours::TwentyFour)
        ),
        "resets 14:05"
    );
    let next = AT_1305 + 86_400;
    assert_eq!(
        reset_text(next, AT_1305, LocalTime::utc()),
        "resets Thu 13:05"
    );
    // The offset in force now would put 23:30 UTC on the next local day; the reset's own does not.
    let late = DAY0 + 23 * 3600 + 1800;
    let by_instant = |t: u64| if t == late { 0 } else { 7200 };
    assert_eq!(
        reset_text(
            late,
            DAY0 + 20 * 3600,
            LocalTime::new(&by_instant, 7200, Hours::TwentyFour)
        ),
        "resets 23:30"
    );
}

/// 2026-03-29 01:00 UTC, the instant Berlin's clocks went from 02:00 CET to 03:00 CEST.
const SWITCH_S: u64 = 1_774_746_000;

#[test]
fn a_reset_at_the_spring_switch_takes_the_offset_that_starts_there() {
    let local = LocalTime::new(
        &berlin_spring,
        berlin_spring(SPRING_NOW_S),
        Hours::TwentyFour,
    );
    assert_eq!(
        reset_text(SWITCH_S, SPRING_NOW_S, local),
        "resets Sun 03:00"
    );
    assert_eq!(
        reset_text(SWITCH_S - 1, SPRING_NOW_S, local),
        "resets Sun 01:59"
    );
}

#[test]
fn a_reset_across_spring_forward_is_written_in_twelve_hours() {
    let local = LocalTime::new(&berlin_spring, berlin_spring(SPRING_NOW_S), Hours::Twelve);
    assert_eq!(
        reset_text(SPRING_RESET_S, SPRING_NOW_S, local),
        "resets Sun 3:30 AM"
    );
    assert_eq!(
        reset_text(SWITCH_S, SPRING_NOW_S, local),
        "resets Sun 3:00 AM"
    );
    assert_eq!(
        reset_text(SWITCH_S - 1, SPRING_NOW_S, local),
        "resets Sun 1:59 AM"
    );
}
