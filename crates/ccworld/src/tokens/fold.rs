//! Moving hourly totals into local days once they are older than [`HOURLY_KEEP_S`], and the
//! earliest time the history covers.
//!
//! Must not know: files, the clock, how the local offset is found.

use super::{HOURLY_KEEP_S, History};

/// The UTC offset in seconds in force at an instant given in seconds since the epoch.
pub type OffsetAt<'a> = &'a dyn Fn(u64) -> i32;

impl History {
    /// Folds into day totals every hour whose local day ends before `now_s` less
    /// [`HOURLY_KEEP_S`]. An hour belongs to the local day of its start, by the offset in
    /// force then, so a day of a clock change holds 23 or 25 hours. A day already folded is
    /// added to, never replaced.
    pub fn fold(&mut self, now_s: u64, offset_at: OffsetAt) {
        let cutoff_day = local_day(now_s.saturating_sub(HOURLY_KEEP_S), offset_at);
        for session in self.sessions.values_mut() {
            let old: Vec<(u64, i64)> = session
                .hours
                .keys()
                .map(|&hour| (hour, local_day(hour, offset_at)))
                .filter(|&(_, day)| day < cutoff_day)
                .collect();
            for (hour, day) in old {
                if let Some(tally) = session.hours.remove(&hour) {
                    session.days.entry(day).or_default().add(&tally);
                }
            }
        }
    }

    /// The earliest instant with totals, in seconds since the epoch: the start of the first
    /// hour, or of the first local day.
    pub fn earliest_s(&self, offset_at: OffsetAt) -> Option<u64> {
        self.sessions
            .values()
            .flat_map(|session| {
                let day = session
                    .days
                    .keys()
                    .next()
                    .map(|&day| day_start(day, offset_at));
                let hour = session.hours.keys().next().copied();
                day.into_iter().chain(hour)
            })
            .min()
    }
}

/// The local date of instant `s`, as days since 1970-01-01.
pub fn local_day(s: u64, offset_at: OffsetAt) -> i64 {
    let local = i64::try_from(s)
        .unwrap_or(i64::MAX)
        .saturating_add(i64::from(offset_at(s)));
    local.div_euclid(86_400)
}

/// When local date `day` began, in seconds since the epoch, by the offset at its UTC midnight.
fn day_start(day: i64, offset_at: OffsetAt) -> u64 {
    let midnight = day.saturating_mul(86_400);
    let at = u64::try_from(midnight).unwrap_or(0);
    u64::try_from(midnight - i64::from(offset_at(at))).unwrap_or(0)
}
