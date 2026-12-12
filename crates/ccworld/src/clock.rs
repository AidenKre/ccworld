//! Time: the current instant, ISO timestamps and the UTC offset at each instant.
//!
//! Must not know: Claude Code's file formats.

use crate::sys;
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Runs `date <args>` and returns its trimmed standard output; tests pass a fake instead.
pub type DateFn = dyn Fn(&[&str]) -> Option<String>;

/// How many per-instant offsets are kept.
const MAX_AT: usize = 16;

/// The longest a "now" offset is trusted, in seconds.
const NOW_TTL_S: u64 = 600;

/// How soon a failed "now" read is retried, in seconds.
const RETRY_S: u64 = 30;

/// DST changes happen on the hour or half hour, so the offset is re-read at each.
const BOUNDARY_S: u64 = 1800;

/// Runs `date`, the absolute path found at start, with `args` under a 1 s deadline.
///
/// `None` when there is no `date`, or it cannot start, times out, exits non-zero or prints
/// nothing.
pub fn system_date(date: Option<&Path>, args: &[&str]) -> Option<String> {
    let date = date?.to_string_lossy();
    let out = sys::run_with_deadline(&date, args, None, Duration::from_secs(1)).ok()?;
    if out.status != Some(0) {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Milliseconds since the Unix epoch; 0 if the clock is before it.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Days from 1970-01-01 to the given civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The `n`-digit number at the start of `b`, if all are ASCII digits.
fn digits(b: &[u8], n: usize) -> Option<i64> {
    let part = b.get(..n)?;
    part.iter().all(u8::is_ascii_digit).then(|| {
        part.iter()
            .fold(0i64, |acc, c| acc * 10 + i64::from(c - b'0'))
    })
}

/// Parses a zone suffix: nothing or `Z` is UTC, `±HH:MM` is that offset. Seconds east.
fn parse_zone(rest: &[u8]) -> Option<i64> {
    match rest {
        b"" | b"Z" => Some(0),
        [sign @ (b'+' | b'-'), tail @ ..] if tail.len() == 5 && tail[2] == b':' => {
            let (h, m) = (digits(tail, 2)?, digits(&tail[3..], 2)?);
            if h > 23 || m > 59 {
                return None;
            }
            let secs = h * 3600 + m * 60;
            Some(if *sign == b'+' { secs } else { -secs })
        }
        _ => None,
    }
}

/// Parses `YYYY-MM-DDTHH:MM:SS[.f{1,9}][Z|±HH:MM]` into epoch milliseconds.
///
/// `None` for anything else, an impossible date or time, or an instant before the epoch.
/// A missing zone is read as UTC.
pub fn parse_iso_ms(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    let separators = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')];
    if separators.iter().any(|&(i, c)| b.get(i) != Some(&c)) {
        return None;
    }
    let year = digits(b, 4)?;
    let month = digits(&b[5..], 2)?;
    let day = digits(&b[8..], 2)?;
    let hour = digits(&b[11..], 2)?;
    let min = digits(&b[14..], 2)?;
    let sec = digits(&b[17..], 2)?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 28 + i64::from(leap),
        _ => return None,
    };
    if day < 1 || day > month_days || hour > 23 || min > 59 || sec > 59 {
        return None;
    }
    let mut rest = b.get(19..)?;
    let mut ms = 0;
    if rest.first() == Some(&b'.') {
        let n = rest[1..].iter().take_while(|c| c.is_ascii_digit()).count();
        if !(1..=9).contains(&n) {
            return None;
        }
        ms = (1..=3).fold(0, |acc, i| {
            acc * 10 + if i <= n { i64::from(rest[i] - b'0') } else { 0 }
        });
        rest = &rest[n + 1..];
    }
    let offset = parse_zone(rest)?;
    let secs = days_from_civil(year, month, day) * 86_400 + hour * 3600 + min * 60 + sec - offset;
    u64::try_from(secs * 1000 + ms).ok()
}

/// Parses `date +%z` output ("+0130") into seconds east of UTC.
pub fn parse_offset(s: &str) -> Option<i32> {
    let b = s.as_bytes();
    if b.len() != 5 {
        return None;
    }
    let sign = match b[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let (h, m) = (digits(&b[1..], 2)?, digits(&b[3..], 2)?);
    if h > 23 || m > 59 {
        return None;
    }
    i32::try_from(sign * (h * 3600 + m * 60)).ok()
}

/// UTC offsets: one for now, refreshed at DST boundaries, and a bounded cache per instant.
#[derive(Debug, Default)]
pub struct Offsets {
    /// The offset now and the second at which it must be read again.
    now: Option<(i32, u64)>,
    /// Offsets by instant.
    at: BTreeMap<u64, i32>,
    /// Instants in `at`, oldest first.
    order: VecDeque<u64>,
}

impl Offsets {
    /// An empty cache.
    pub fn new() -> Offsets {
        Offsets::default()
    }

    /// The offset in seconds east of UTC now.
    ///
    /// Re-read when `now_s` crosses a :00 or :30 boundary and at least every 10 minutes. When
    /// `date` gives nothing usable the last good offset is kept (0 if there never was one) and
    /// the read is retried after 30 s, not on every call. A read that differs from the last
    /// one drops the per-instant cache of [`Offsets::at`].
    pub fn current(&mut self, now_s: u64, date: &DateFn) -> i32 {
        if let Some((offset, next)) = self.now
            && now_s < next
        {
            return offset;
        }
        let read = date(&["+%z"]).and_then(|s| parse_offset(&s));
        let boundary = (now_s / BOUNDARY_S + 1) * BOUNDARY_S;
        let ttl = if read.is_some() { NOW_TTL_S } else { RETRY_S };
        let offset = read.or(self.now.map(|(o, _)| o)).unwrap_or(0);
        // A new offset makes every cached instant wrong, and so is a 0 cached before any good
        // read. A zone change to one with the same offset now goes unseen: its cached instants
        // stay until newer ones push them out.
        if self.now.is_some_and(|(o, _)| o != offset) {
            self.at.clear();
            self.order.clear();
        }
        self.now = Some((offset, boundary.min(now_s + ttl)));
        offset
    }

    /// The offset in force at `epoch_s`, so a reset after a DST change shows the right hour.
    ///
    /// Tries BSD `date -r`, then GNU `date -d @`; when both fail the
    /// [`Offsets::current`] value is cached for that instant, so a bad instant never respawns `date`.
    pub fn at(&mut self, epoch_s: u64, now_s: u64, date: &DateFn) -> i32 {
        if let Some(offset) = self.try_at(epoch_s, date) {
            return offset;
        }
        let offset = self.current(now_s, date);
        self.remember(epoch_s, offset);
        offset
    }

    /// The offset in force at `epoch_s` as `date` says it, or `None` when neither form of
    /// `date` gives an answer. Only an answer is remembered: a failure is asked again, so a
    /// guess never stands for the instant.
    pub fn try_at(&mut self, epoch_s: u64, date: &DateFn) -> Option<i32> {
        if let Some(&offset) = self.at.get(&epoch_s) {
            return Some(offset);
        }
        let stamp = epoch_s.to_string();
        let at_stamp = format!("@{stamp}");
        let found = date(&["-r", &stamp, "+%z"])
            .and_then(|s| parse_offset(&s))
            .or_else(|| date(&["-d", &at_stamp, "+%z"]).and_then(|s| parse_offset(&s)))?;
        self.remember(epoch_s, found);
        Some(found)
    }

    /// Keeps `offset` for `epoch_s`, forgetting the oldest instant when the cache is full.
    fn remember(&mut self, epoch_s: u64, offset: i32) {
        if self.order.len() >= MAX_AT
            && let Some(old) = self.order.pop_front()
        {
            self.at.remove(&old);
        }
        self.at.insert(epoch_s, offset);
        self.order.push_back(epoch_s);
    }
}

/// The last second of year 9999: no real reset time is later, so a larger one is junk.
pub const MAX_EPOCH_S: u64 = 253_402_300_799;

/// `epoch_s` if it is a time a clock could show, else `None`.
///
/// For a timestamp read from outside (statusline, transcript): an absurd one is treated as
/// unknown rather than shown as a wrong countdown.
pub fn plausible_epoch_s(epoch_s: u64) -> Option<u64> {
    (epoch_s <= MAX_EPOCH_S).then_some(epoch_s)
}

/// Local time split into whole days since 1970-01-01 and the second of the day.
fn local_split(epoch_s: u64, offset_s: i32) -> (i64, i64) {
    let local = i64::try_from(epoch_s)
        .unwrap_or(i64::MAX)
        .saturating_add(i64::from(offset_s));
    (local.div_euclid(86_400), local.rem_euclid(86_400))
}

/// How the hour of a time of day is written: the setting every shown time follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hours {
    /// `13:05`.
    #[default]
    TwentyFour,
    /// `1:05 PM`.
    Twelve,
}

impl Hours {
    /// The word the settings file keeps for this choice.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Hours::TwentyFour => "24h",
            Hours::Twelve => "12h",
        }
    }

    /// The choice a settings file's word stands for, `None` for any other word.
    #[must_use]
    pub fn from_text(s: &str) -> Option<Hours> {
        [Hours::TwentyFour, Hours::Twelve]
            .into_iter()
            .find(|h| h.text() == s)
    }
}

/// The local time of day as `13:05`, or `1:05 PM` with no leading zero, as `hours` says. The
/// one place a time of day is written, so that none can ignore the setting.
#[must_use]
pub fn time_of_day(epoch_s: u64, offset_s: i32, hours: Hours) -> String {
    let (_, sec) = local_split(epoch_s, offset_s);
    let (hour, minute) = (sec / 3600, sec % 3600 / 60);
    match hours {
        Hours::TwentyFour => format!("{hour:02}:{minute:02}"),
        Hours::Twelve => {
            let clock_hour = if hour % 12 == 0 { 12 } else { hour % 12 };
            let half = if hour < 12 { "AM" } else { "PM" };
            format!("{clock_hour}:{minute:02} {half}")
        }
    }
}

/// The local weekday as "Mon".."Sun".
pub fn weekday(epoch_s: u64, offset_s: i32) -> &'static str {
    const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let (day, _) = local_split(epoch_s, offset_s);
    // Day 0 (1970-01-01) was a Thursday, index 3.
    NAMES[usize::try_from((day + 3).rem_euclid(7)).unwrap_or(0)]
}

/// The local date as "3 Nov".
pub fn day_month(epoch_s: u64, offset_s: i32) -> String {
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // Civil date from days since 1970-01-01, counted from 1 March so the leap day ends a year.
    let shifted = local_split(epoch_s, offset_s).0 + 719_468;
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    format!(
        "{day} {}",
        NAMES[usize::try_from(month - 1).unwrap_or(0).min(11)]
    )
}

/// Whether two instants, each in the offset in force at it, fall on the same local calendar
/// day. Each pair is an epoch second and its offset, because the offset can change between
/// them.
pub fn same_local_day((a_s, a_off): (u64, i32), (b_s, b_off): (u64, i32)) -> bool {
    local_split(a_s, a_off).0 == local_split(b_s, b_off).0
}

#[cfg(test)]
mod tests;
