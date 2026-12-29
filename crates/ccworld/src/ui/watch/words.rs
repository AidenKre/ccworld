//! The watch's words: the sum of the span, the lines about what was not seen, and each cell of
//! a session's row.
//!
//! Must not know: where on the screen anything goes, keys.

use super::{Story, What};
use crate::clock::{same_local_day, time_of_day, weekday};
use crate::model::types::Activity;
use crate::ui::text::{LocalTime, SEP, Tone, block_word};

/// Gaps written one by one; with more, they are summed.
const GAPS_LISTED: usize = 3;
/// The shortest gap that is worth a mention: a restart takes seconds.
const GAP_MIN_MS: u64 = 60_000;

/// The box's title.
pub(super) fn title(span_h: u64) -> String {
    let hours = if span_h == 1 { "hour" } else { "hours" };
    format!("watch{SEP}last {span_h} {hours}")
}

/// A length of time as `7h 10m`, `3h`, `45m` or `<1m`.
pub(super) fn duration(ms: u64) -> String {
    let minutes = ms / 60_000;
    match (minutes / 60, minutes % 60) {
        (0, 0) => "<1m".to_owned(),
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// The time of day at `at_ms`, with its weekday when that is not the day of `now_ms`.
pub(super) fn when(at_ms: u64, now_ms: u64, local: LocalTime) -> String {
    let (at, now) = (at_ms / 1000, now_ms / 1000);
    let offset = (local.offset_at)(at);
    let time = time_of_day(at, offset, local.hours);
    if same_local_day((at, offset), (now, local.now_offset_s)) {
        time
    } else {
        format!("{} {time}", weekday(at, offset))
    }
}

/// The first line: what the sessions did, the parts that are zero left out. `None` when only a
/// plan limit happened, which has a line of its own.
pub(super) fn summary(story: &Story) -> Option<String> {
    let t = &story.totals;
    let mut parts = Vec::new();
    if t.finished > 0 {
        parts.push(format!("{} finished", t.finished));
    }
    if t.waited > 0 {
        let all = duration(t.waited_ms);
        parts.push(format!("{} waited for you, {all} in all", t.waited));
    }
    if t.failed > 0 {
        parts.push(format!("{} failed", t.failed));
    }
    if t.limited > 0 {
        parts.push(format!("{} hit the limit", t.limited));
    }
    match (parts.is_empty(), story.limits.is_empty()) {
        (false, _) => Some(parts.join(SEP)),
        (true, true) => Some("nothing happened".to_owned()),
        (true, false) => None,
    }
}

/// When the logbook starts, for a span that starts before it.
pub(super) fn known(story: &Story, local: LocalTime) -> Option<String> {
    let from = story.known_from_ms?;
    let at = when(from, story.now_ms, local);
    Some(format!("the logbook knows from {at}"))
}

/// When ccworld was not open.
pub(super) fn gaps(story: &Story, local: LocalTime) -> Option<String> {
    let seen: Vec<&(u64, u64)> = story
        .gaps
        .iter()
        .filter(|(from, to)| to.saturating_sub(*from) >= GAP_MIN_MS)
        .collect();
    if seen.is_empty() {
        return None;
    }
    if seen.len() > GAPS_LISTED {
        let all = seen.iter().map(|(from, to)| to - from).sum();
        let (n, all) = (seen.len(), duration(all));
        return Some(format!("not watching {n} times, {all} in all"));
    }
    let at = |ms| when(ms, story.now_ms, local);
    let each: Vec<String> = seen
        .iter()
        .map(|(from, to)| format!("{}-{}", at(*from), at(*to)))
        .collect();
    Some(format!("not watching {}", each.join(", ")))
}

/// The plan limit hit, or how often and the last.
pub(super) fn limit(story: &Story, local: LocalTime) -> Option<String> {
    let last = story.limits.last()?;
    let at = when(last.at_ms, story.now_ms, local);
    let mut line = match story.limits.len() {
        1 => format!("plan limit hit {at}"),
        n => format!("plan limit hit {n} times, last {at}"),
    };
    if let Some(reset) = last.resets_at_s {
        let reset = when(reset.saturating_mul(1000), story.now_ms, local);
        line.push_str(", resets ");
        line.push_str(&reset);
    }
    Some(line)
}

/// What a session does now, in one word, and how loudly.
pub(super) fn now_word(activity: Option<&Activity>) -> (&'static str, Tone) {
    match activity {
        None => ("ended", Tone::Quiet),
        Some(Activity::Blocked { reason, .. }) => (block_word(reason), Tone::Alert),
        Some(
            Activity::Done { .. }
            | Activity::Background {
                agents: 0,
                seen: false,
                ..
            },
        ) => ("done", Tone::Good),
        Some(Activity::CutOff { .. }) => ("cut off", Tone::Alert),
        Some(Activity::Background { agents: 0, .. } | Activity::Anchored { .. }) => {
            ("idle", Tone::Quiet)
        }
        Some(Activity::Working | Activity::Background { .. }) => ("working", Tone::Text),
        Some(Activity::Limited { .. }) => ("limit", Tone::Quiet),
        Some(Activity::Error { .. }) => ("error", Tone::Danger),
    }
}

/// A session's latest event with its time, and how loudly.
pub(super) fn latest(what: What, at_ms: u64, now_ms: u64, local: LocalTime) -> (String, Tone) {
    let (words, tone) = match what {
        What::Waiting => ("waiting since", Tone::Alert),
        What::Waited => ("waited until", Tone::Text),
        What::Failed => ("failed", Tone::Danger),
        What::Limited => ("hit the limit", Tone::Text),
        What::CutOff => ("cut off at", Tone::Alert),
        What::Finished => ("finished", Tone::Text),
        What::Left => ("left", Tone::Quiet),
    };
    (format!("{words} {}", when(at_ms, now_ms, local)), tone)
}
