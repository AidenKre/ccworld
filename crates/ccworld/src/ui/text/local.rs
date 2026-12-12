//! The local clock as the words need it: the offset at any instant a time is shown for, the
//! offset now, which a day comparison needs beside the first, and how the hour is written.
//!
//! Must not know: where offsets come from, or files. Only the offset function the caller passes
//! may run `date` (`clock::Offsets::at` does); rendering asks it and must never run `date`.

use crate::clock::Hours;

/// Maps an epoch second to the UTC offset in force at that instant.
pub type OffsetAt<'a> = &'a dyn Fn(u64) -> i32;

/// What the words need to put an instant on the local clock.
#[derive(Clone, Copy)]
pub struct LocalTime<'a> {
    /// The offset in force at an instant, for the instant a time is shown for. Behind it may be
    /// `date` (through `clock::Offsets::at`), so it is asked only about those instants.
    pub offset_at: OffsetAt<'a>,
    /// The offset in force now, in seconds east of UTC: cached by its caller, so asking it
    /// costs nothing, which `offset_at` of "now" would not.
    pub now_offset_s: i32,
    /// How the hour of a time of day is written.
    pub hours: Hours,
}

/// Always the offset 0, for tests and pictures that stand on no time zone.
const UTC: &dyn Fn(u64) -> i32 = &|_| 0;

impl<'a> LocalTime<'a> {
    /// `offset_at`, with `now_offset_s` as the offset now and the hour written as `hours` says.
    #[must_use]
    pub fn new(offset_at: OffsetAt<'a>, now_offset_s: i32, hours: Hours) -> LocalTime<'a> {
        LocalTime {
            offset_at,
            now_offset_s,
            hours,
        }
    }

    /// The same clock with the hour written as `hours` says.
    #[must_use]
    pub fn with_hours(self, hours: Hours) -> LocalTime<'a> {
        LocalTime { hours, ..self }
    }
}

impl LocalTime<'static> {
    /// UTC at every instant, in 24-hour time.
    #[must_use]
    pub fn utc() -> LocalTime<'static> {
        LocalTime::new(UTC, 0, Hours::TwentyFour)
    }
}
