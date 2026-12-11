//! What the live bench itself does while the app runs: once a second it reads the process
//! and, for a busy run, writes more of the sessions.
//!
//! Must not know: the app, or what is made of the readings.

use std::io;
use std::time::{Duration, Instant};

use super::state::Busy;
use crate::bench::gauge::Gauge;
use crate::clock::now_ms;

/// The bench's own work, done between two ticks so that it overlaps neither: once a second it
/// reads the process and, for a busy run, writes.
pub(super) struct Chores {
    /// When the next second's work is due.
    due: Instant,
    /// Seconds worked.
    second: u64,
    /// Reads the process.
    pub(super) gauge: Gauge,
    /// Keeps the sessions working.
    busy: Option<Busy>,
    /// Microseconds the writing took, which are not the app's.
    pub(super) writing_us: u64,
    /// The first write that failed.
    pub(super) failed: Option<io::Error>,
}

impl Chores {
    /// The chores of a run that starts now.
    pub(super) fn new(gauge: Gauge, busy: Option<Busy>) -> Chores {
        Chores {
            due: Instant::now() + Duration::from_secs(1),
            second: 0,
            gauge,
            busy,
            writing_us: 0,
            failed: None,
        }
    }

    /// Does the work of a second, if one is due at `now`.
    pub(super) fn work(&mut self, now: Instant) {
        if now < self.due {
            return;
        }
        self.due += Duration::from_secs(1);
        self.second += 1;
        if let Some(busy) = &mut self.busy {
            let from = Instant::now();
            if let Err(e) = busy.write(now_ms()) {
                self.failed.get_or_insert(e);
            }
            self.writing_us += micros(from.elapsed());
        }
        self.gauge.sample(self.second);
    }
}

/// `time` in whole microseconds.
pub(super) fn micros(time: Duration) -> u64 {
    u64::try_from(time.as_micros()).unwrap_or(u64::MAX)
}
