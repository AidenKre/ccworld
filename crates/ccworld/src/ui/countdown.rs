//! A time left as words: `3d 4h`, `1d 23h 59m 59s`, `4h 03m 12s`, `9m 09s`, `9s`. It is given
//! two instants in epoch seconds, so a clock change, a time zone or the 12 or 24 hour setting
//! cannot move it.
//!
//! Must not know: the clock, files, where the words go or how they look.

/// Seconds in an hour.
const HOUR: u64 = 3600;
/// Seconds in a day.
const DAY: u64 = 24 * HOUR;
/// From this much time left the seconds stop: days and hours only, which change once an hour.
const DAYS_AND_HOURS_FROM: u64 = 48 * HOUR;

/// Which windows of the top bar show a countdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counting {
    /// The five-hour window's.
    pub five: bool,
    /// The seven-day window's.
    pub seven: bool,
}

impl Counting {
    /// No countdown: the bar as it was before them.
    pub const NONE: Counting = Counting {
        five: false,
        seven: false,
    };

    /// The countdowns a bar steps down through as room runs out, widest first: the seven-day
    /// one goes first, because its figure changes least and tells least.
    pub const LADDER: [Counting; 3] = [
        Counting {
            five: true,
            seven: true,
        },
        Counting {
            five: true,
            seven: false,
        },
        Counting::NONE,
    ];
}

/// The time from `now_s` to `resets_at_s` as words, or `None` when it has come or gone: the
/// bar still says when the window reset, and a countdown of zero would say nothing more.
///
/// At 48 hours or more it is days and hours (`3d 4h`). Below that it is every unit from the
/// largest one that is not zero down to seconds. The units after the first have two digits, so
/// the text changes width only when the leading unit gains or loses one, and what follows it in
/// the bar moves only then.
#[must_use]
pub fn countdown(resets_at_s: u64, now_s: u64) -> Option<String> {
    let left = resets_at_s.checked_sub(now_s).filter(|&left| left > 0)?;
    let units = [
        (left / DAY, 'd'),
        (left % DAY / HOUR, 'h'),
        (left % HOUR / 60, 'm'),
        (left % 60, 's'),
    ];
    if left >= DAYS_AND_HOURS_FROM {
        return Some(format!("{}d {}h", units[0].0, units[1].0));
    }
    let lead = units.iter().position(|&(n, _)| n > 0)?;
    let words: Vec<String> = units[lead..]
        .iter()
        .enumerate()
        .map(|(i, &(n, unit))| {
            if i == 0 {
                format!("{n}{unit}")
            } else {
                format!("{n:02}{unit}")
            }
        })
        .collect();
    Some(words.join(" "))
}

#[cfg(test)]
mod tests;
