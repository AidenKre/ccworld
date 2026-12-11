//! What the live bench itself does while the app runs: once a second it reads the process
//! and, for a busy run, writes more of the sessions. The CPU of this work is counted with the
//! app's: the standard library cannot tell the two apart, and a guess could report less than
//! the app used.
//!
//! Must not know: the app, or what is made of the readings.

use std::io;
use std::time::{Duration, Instant};

use super::state::Busy;
use crate::bench::gauge::{Gauge, Used};
use crate::clock::now_ms;

/// The bench's own work, done between two ticks so that it overlaps neither: once a second it
/// reads the process and, for a busy run, writes.
pub(super) struct Chores {
    /// When the next second's work is due.
    due: Instant,
    /// Seconds worked.
    second: u64,
    /// Reads the process.
    gauge: Gauge,
    /// Keeps the sessions working.
    busy: Option<Busy>,
    /// The first write that failed.
    failed: Option<io::Error>,
}

impl Chores {
    /// The chores of a run that starts now.
    pub(super) fn new(gauge: Gauge, busy: Option<Busy>) -> Chores {
        Chores {
            due: Instant::now() + Duration::from_secs(1),
            second: 0,
            gauge,
            busy,
            failed: None,
        }
    }

    /// Does the work of a second, if one is due at `now`; until the first is, reads the
    /// footprint, which is when the app reads the most.
    pub(super) fn work(&mut self, now: Instant) {
        if now < self.due {
            if self.second == 0 {
                self.gauge.sample_start();
            }
            return;
        }
        self.due += Duration::from_secs(1);
        self.second += 1;
        if let Some(busy) = &mut self.busy
            && let Err(e) = busy.write(now_ms())
        {
            self.failed.get_or_insert(e);
        }
        self.gauge.sample(self.second);
    }

    /// What the run of `wall_us` used, with `children_us` of CPU time of processes it
    /// started, or the first write that failed.
    pub(super) fn finish(self, wall_us: u64, children_us: u64) -> io::Result<Used> {
        match self.failed {
            Some(e) => Err(e),
            None => Ok(self.gauge.finish(wall_us, children_us)),
        }
    }
}

/// `time` in whole microseconds.
pub(super) fn micros(time: Duration) -> u64 {
    u64::try_from(time.as_micros()).unwrap_or(u64::MAX)
}
