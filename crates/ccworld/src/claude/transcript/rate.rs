//! Which replies the rate counts, and from when. A reply's line can reach its file long after
//! the time it carries: a median of 9 s and up to 42 s in the transcripts measured, longest
//! for long replies. Counted at that time, such a reply is partly or wholly outside the rate's
//! span before anyone can read it.
//!
//! Must not know: which files are read, the lines' format, pixels.

use std::collections::BTreeMap;

use super::TranscriptFacts;

/// The span `tokens_per_min` counts over, in milliseconds: the minute of a per-minute rate.
/// Also the longest gap between two polls across which the files still count as followed.
pub(super) const SPAN_MS: u64 = 60_000;
/// A line that arrives stamped longer ago than this is not a reply just finished but a file
/// written anew, or one read after the machine slept, so it counts at its time.
const LATE_MS: u64 = 300_000;
/// How long a counted reply's id is remembered, so that neither its later lines nor a file read
/// a second time count it again. Longer than `LATE_MS`, past which a line cannot count anew.
const REMEMBER_MS: u64 = 600_000;

/// The time of each reply one reader has counted lately, by `message.id`.
pub(super) type Counted = BTreeMap<String, u64>;

/// A reply read from a line: (`message.id` if it has one, `ts_ms`, output tokens).
pub(super) type Said = (Option<String>, u64, u64);

/// Output tokens of the session and its subagents in the 60 s ending at `now_ms` (start
/// excluded, end included): its rate in tokens per minute.
pub fn tokens_per_min(f: &TranscriptFacts, now_ms: u64) -> u32 {
    let from = now_ms.saturating_sub(SPAN_MS);
    let sum: u64 = f
        .rate_samples
        .iter()
        .filter(|(at, _)| *at > from && *at <= now_ms)
        .map(|(_, n)| n)
        .sum();
    u32::try_from(sum).unwrap_or(u32::MAX)
}

/// Adds to `samples` the (time it counts from, output tokens) of `said`, unless `counted` has
/// its id or that time has left the span; true when added. A reply stamped [`REMEMBER_MS`] or
/// longer ago is neither counted nor remembered. `arrived` says its line was written
/// while the file was followed: it then counts from `now_ms`, when it is first read. A line that
/// was already there counts at its own time.
pub(super) fn count(
    counted: &mut Counted,
    samples: &mut Vec<(u64, u64)>,
    said: Said,
    arrived: bool,
    now_ms: u64,
) -> bool {
    let (id, ts, tokens) = said;
    // Too old to count, and `forget` would drop its id at the next poll. A replayed file holds
    // thousands of such replies, and their ids alone were megabytes of footprint.
    if now_ms.saturating_sub(ts) >= REMEMBER_MS {
        return false;
    }
    if id.is_some_and(|id| counted.insert(id, ts).is_some()) {
        return false;
    }
    let new = arrived && now_ms.saturating_sub(ts) <= LATE_MS;
    let at = if new { now_ms } else { ts };
    let inside = at > now_ms.saturating_sub(SPAN_MS);
    if inside {
        samples.push((at, tokens));
    }
    inside
}

/// Drops the samples that have left the span, and the ids old enough to forget.
pub(super) fn forget(counted: &mut Counted, samples: &mut Vec<(u64, u64)>, now_ms: u64) {
    let from = now_ms.saturating_sub(SPAN_MS);
    samples.retain(|(at, _)| *at > from);
    let old = now_ms.saturating_sub(REMEMBER_MS);
    counted.retain(|_, ts| *ts > old);
}
