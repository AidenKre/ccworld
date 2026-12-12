//! The local time zone as the words need it: the offset at any instant a time is shown for,
//! and the offset now, which a day comparison needs beside the first.
//!
//! Must not know: where offsets come from, `date`, files.

/// Maps an epoch second to the UTC offset in force at that instant.
pub type OffsetAt<'a> = &'a dyn Fn(u64) -> i32;

/// What the words need to put an instant on the local clock.
#[derive(Clone, Copy)]
pub struct LocalTime<'a> {
    /// The offset in force at an instant, for the instant a time is shown for. It may run
    /// `date`, so it is asked only about those.
    pub offset_at: OffsetAt<'a>,
    /// The offset in force now, in seconds east of UTC: cached by its caller, so asking it
    /// costs nothing, which `offset_at` of "now" would not.
    pub now_offset_s: i32,
}

/// Always the offset 0, for tests and pictures that stand on no time zone.
const UTC: &dyn Fn(u64) -> i32 = &|_| 0;

impl<'a> LocalTime<'a> {
    /// `offset_at`, with `now_offset_s` as the offset now.
    #[must_use]
    pub fn new(offset_at: OffsetAt<'a>, now_offset_s: i32) -> LocalTime<'a> {
        LocalTime {
            offset_at,
            now_offset_s,
        }
    }
}

impl LocalTime<'static> {
    /// UTC at every instant.
    #[must_use]
    pub fn utc() -> LocalTime<'static> {
        LocalTime::new(UTC, 0)
    }
}
