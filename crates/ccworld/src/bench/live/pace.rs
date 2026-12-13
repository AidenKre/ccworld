//! The time a live run goes by: the clock its loop reads and the way its terminal passes a
//! wait. The two come as a pair, as a clock that only a wait moves would stand still under a
//! real sleep.
//!
//! Must not know: the app, or what is drawn.

use std::time::Duration;

use crate::clock::now_ms;

/// Passes a wait of the first length, of which the terminal has already spent the second.
pub(super) type Wait = Box<dyn FnMut(Duration, Duration)>;

/// The time a live run goes by.
pub(super) struct Pace {
    /// Milliseconds since the Unix epoch.
    pub(super) clock: Box<dyn Fn() -> u64>,
    /// Passes the terminal's waits on that clock.
    pub(super) wait: Wait,
}

impl Pace {
    /// The machine's clock and a real sleep.
    pub(super) fn real() -> Pace {
        Pace {
            clock: Box::new(now_ms),
            wait: Box::new(sleep_rest),
        }
    }
}

/// Sleeps what is left of `timeout` after `spent`.
pub(super) fn sleep_rest(timeout: Duration, spent: Duration) {
    std::thread::sleep(timeout.saturating_sub(spent));
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn a_real_wait_sleeps_what_is_left_of_it() {
        let from = Instant::now();
        sleep_rest(Duration::from_millis(30), Duration::from_millis(10));
        assert!(from.elapsed() >= Duration::from_millis(20));
    }
}
