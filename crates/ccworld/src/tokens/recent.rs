//! The output tokens of the last hours, hour by hour, all sessions together.
//!
//! Must not know: who reads them or how they are shown.

use super::{History, hour_of};

/// How many hours [`History::recent_output`] gives.
pub const RECENT_HOURS: usize = 16;

impl History {
    /// The output tokens of every session, live, ended and the keeper alike, in each of the
    /// [`RECENT_HOURS`] UTC hours that end with the one `now_ms` falls in, the oldest first.
    #[must_use]
    pub fn recent_output(&self, now_ms: u64) -> [u64; RECENT_HOURS] {
        let now = hour_of(now_ms);
        let mut out = [0_u64; RECENT_HOURS];
        let first = now.saturating_sub((RECENT_HOURS as u64 - 1) * 3600);
        for session in self.sessions.values() {
            for (&hour, tally) in session.hours.range(first..=now) {
                let ago = usize::try_from((now - hour) / 3600).unwrap_or(RECENT_HOURS);
                if let Some(slot) = RECENT_HOURS
                    .checked_sub(ago + 1)
                    .and_then(|i| out.get_mut(i))
                {
                    *slot = slot.saturating_add(tally.counts.output);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
