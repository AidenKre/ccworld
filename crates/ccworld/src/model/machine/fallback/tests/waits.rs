//! The two waits the fallback relies on.

use super::super::{IDLE_FALLBACK_MS, RATE_LIMIT_SILENCE_MS};

#[test]
fn the_waits_are_a_minute_and_five_seconds() {
    assert_eq!(RATE_LIMIT_SILENCE_MS, 60_000);
    assert_eq!(IDLE_FALLBACK_MS, 5_000);
}
