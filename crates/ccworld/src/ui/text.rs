//! The words the screen shows, as toned segments: ship labels, the top bar, the detail panel,
//! reset times and the words of desktop notifications.
//!
//! Must not know: files, terminal bytes, colours, where anything is placed.

mod clash;
mod local;

use crate::clock::{same_local_day, time_of_day, weekday};
use crate::model::notify::{Notice, NoticeKind};
use crate::model::types::{Activity, BlockReason, FleetView, Session, UsageWindow};
use crate::text::width;
pub use crate::text::{ago, clean, truncate};
use crate::ui::cold::{self, Cold};
use crate::ui::countdown::{Counting, countdown};
pub use local::{LocalTime, OffsetAt};

/// How a piece of text is meant to look; the colours are chosen elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Ordinary text.
    Text,
    /// Names and other emphasis.
    Bright,
    /// Secondary text.
    Quiet,
    /// Separators.
    Dim,
    /// Needs attention.
    Alert,
    /// Something failed.
    Danger,
    /// Finished well.
    Good,
}

impl Tone {
    /// True for the tones drawn in bold: `Bright`, `Alert` and `Danger`.
    #[must_use]
    pub fn is_bold(self) -> bool {
        matches!(self, Tone::Bright | Tone::Alert | Tone::Danger)
    }
}

/// A piece of text and its tone.
pub type Seg = (String, Tone);
/// Joins the parts of a line.
pub const SEP: &str = " · ";

/// Longest text of one segment or notification part, in cells.
const MAX: usize = 120;

/// The segments cut to `max` cells, ending in `…` where text was cut.
#[must_use]
pub fn fit(segs: &[Seg], max: usize) -> Vec<Seg> {
    let mut out = Vec::new();
    let mut left = max;
    for (text, tone) in segs {
        if left == 0 {
            break;
        }
        let part = truncate(text, left);
        left = left.saturating_sub(width(&part));
        let cut = part != *text;
        out.push((part, *tone));
        if cut {
            break;
        }
    }
    out
}

/// Cleaned and cut to `MAX` cells.
fn tidy(s: &str) -> String {
    truncate(&clean(s), MAX)
}

/// An error's message tidied, or `None` when nothing readable is left of it. The hook path
/// stands in the word `error` for a missing message, which must not be shown twice.
fn error_text(message: &str) -> Option<String> {
    Some(tidy(message)).filter(|m| !m.trim().is_empty() && m != "error")
}

fn seg(s: impl Into<String>, t: Tone) -> Seg {
    (s.into(), t)
}

/// Joins groups of segments with a dim separator.
fn join(groups: Vec<Vec<Seg>>) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    for g in groups {
        if !out.is_empty() {
            out.push(seg(SEP, Tone::Dim));
        }
        out.extend(g);
    }
    out
}

/// `resets 13:05` (or `resets 1:05 PM`), or `resets Fri 13:05` when that is not today. The time
/// is in the offset in force at the reset, and "today" is judged with each instant in the offset
/// of its own.
#[must_use]
pub fn reset_text(resets_at_s: u64, now_s: u64, local: LocalTime) -> String {
    let off = (local.offset_at)(resets_at_s);
    let time = time_of_day(resets_at_s, off, local.hours);
    if same_local_day((resets_at_s, off), (now_s, local.now_offset_s)) {
        format!("resets {time}")
    } else {
        format!("resets {} {time}", weekday(resets_at_s, off))
    }
}

/// What follows a rate's figure.
const RATE_UNIT: &str = "/min";

/// A rate of `n` tokens a minute as `840/min`, `1.4k/min` or `14k/min`. It is cut off,
/// never rounded up, so no figure below a million is wider than `RATE_CELLS`.
fn rate_text(n: u64) -> String {
    let figure = match n {
        0..=999 => n.to_string(),
        1_000..=9_999 => format!("{}.{}k", n / 1000, n % 1000 / 100),
        _ => format!("{}k", n / 1000),
    };
    format!("{figure}{RATE_UNIT}")
}

/// The label under a ship: its name, one figure that depends on what it is doing, and, while
/// it has subagents, how many. The count comes last, after a `Dim` separator: on a label cut by
/// [`place_labels`](crate::ui::labels::place_labels) it is the first part to go.
#[must_use]
pub fn ship_label(s: &Session, now_ms: u64) -> Vec<Seg> {
    let age = |since: u64| ago(now_ms.saturating_sub(since));
    let name_tone = match s.activity {
        Activity::Anchored { .. } | Activity::Limited { .. } => Tone::Quiet,
        _ => Tone::Bright,
    };
    let mut out = vec![seg(tidy(&s.name), name_tone)];
    let cold = chill(s, now_ms).map(|c| {
        let tone = if c.left_ms.is_some() {
            Tone::Alert
        } else {
            Tone::Text
        };
        (format!(" {}", cold::label_text(&c)), tone)
    });
    let figure = cold.or_else(|| match &s.activity {
        Activity::Working => Some((
            format!(" {}", rate_text(s.tokens_per_min.into())),
            Tone::Text,
        )),
        Activity::Anchored { .. } => None,
        Activity::Blocked { reason, since_ms } => Some((
            format!(" {} {}", block_word(reason), age(*since_ms)),
            Tone::Alert,
        )),
        Activity::Done { since_ms } => Some((format!(" done {}", age(*since_ms)), Tone::Good)),
        Activity::Error { .. } => Some((" error".to_string(), Tone::Danger)),
        Activity::Limited { .. } => Some((" limit".to_string(), Tone::Quiet)),
    });
    out.extend(figure);
    // In every state: a background agent outlives the turn that started it.
    if s.subagents > 0 {
        let noun = if s.subagents == 1 { "agent" } else { "agents" };
        out.push(seg(SEP, Tone::Dim));
        out.push(seg(format!("{} {noun}", s.subagents), Tone::Text));
    }
    out
}

/// The keeper's label while it runs: what [`ship_label`] says of its session, whose name is
/// `keeper`, with `idle` added for an anchored one, so the label always says what it is doing.
#[must_use]
pub fn keeper_label(s: &Session, now_ms: u64) -> Vec<Seg> {
    let mut out = ship_label(s, now_ms);
    if matches!(s.activity, Activity::Anchored { .. }) && chill(s, now_ms).is_none() {
        out.insert(1, seg(" idle", Tone::Quiet));
    }
    out
}

/// Cells the keeper's label reserves for its rate's figure: `9.9k` and `999k` are the widest.
const RATE_CELLS: usize = 4;
/// Cells each other figure of the keeper's label, an age or a clock time, is placed as.
const FIGURE_CELLS: usize = 3;

/// Cells a run of segments occupies.
#[must_use]
pub fn cells(segs: &[Seg]) -> usize {
    segs.iter().map(|(t, _)| width(t)).sum()
}

/// The width a [`keeper_label`] is placed by, which no changing figure alters: a rate's figure
/// counts as `RATE_CELLS`, each other run of digits as `FIGURE_CELLS`, and the count of agents,
/// which comes and goes, not at all.
#[must_use]
pub fn keeper_room(label: &[Seg]) -> usize {
    let head: String = label
        .iter()
        .take_while(|(text, tone)| (text.as_str(), *tone) != (SEP, Tone::Dim))
        .map(|(text, _)| text.as_str())
        .collect();
    if let Some(before) = head.strip_suffix(RATE_UNIT) {
        let words = before.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == 'k');
        return width(words) + RATE_CELLS + width(RATE_UNIT);
    }
    let figures = head
        .split(|c: char| !c.is_ascii_digit())
        .filter(|run| !run.is_empty())
        .count();
    let words: String = head.chars().filter(|c| !c.is_ascii_digit()).collect();
    width(&words) + figures * FIGURE_CELLS
}

/// `5h 61% · resets 13:05` as segments, and ` (4h 03m 12s)` after it when `counting`; the figure
/// turns alert from 90%.
fn window(label: &str, w: &UsageWindow, now_s: u64, local: LocalTime, counting: bool) -> Vec<Seg> {
    let tone = if w.used_pct >= 90 {
        Tone::Alert
    } else {
        Tone::Text
    };
    let mut out = vec![
        seg(format!("{label} {}%", w.used_pct), tone),
        seg(SEP, Tone::Dim),
        seg(reset_text(w.resets_at_s, now_s, local), Tone::Quiet),
    ];
    if counting && let Some(left) = countdown(w.resets_at_s, now_s) {
        out.push(seg(format!(" ({left})"), Tone::Quiet));
    }
    out
}

/// The line across the top: plan usage, then the fleet in numbers.
#[must_use]
pub fn top_bar(view: &FleetView, now_ms: u64, local: LocalTime) -> Vec<Seg> {
    top_bar_counting(view, now_ms, local, Counting::NONE)
}

/// [`top_bar`] with the time left to each window of `counting` after its reset time. A window
/// that has reset, or whose reset is not known, has none.
#[must_use]
pub fn top_bar_counting(
    view: &FleetView,
    now_ms: u64,
    local: LocalTime,
    counting: Counting,
) -> Vec<Seg> {
    let secs = now_ms / 1000;
    let mut groups: Vec<Vec<Seg>> = Vec::new();
    if let Some(limit) = &view.plan_limit {
        let text = format!(
            "plan limit{SEP}{}",
            reset_text(limit.resets_at_s, secs, local)
        );
        groups.push(vec![seg(text, Tone::Danger)]);
    }
    let usage = view.usage.as_ref();
    let five = usage.and_then(|u| u.five_hour.as_ref());
    let seven = usage.and_then(|u| u.seven_day.as_ref());
    if let Some(w) = five {
        groups.push(window("5h", w, secs, local, counting.five));
    }
    if let Some(w) = seven {
        groups.push(window("7d", w, secs, local, counting.seven));
    }
    if five.is_none() && seven.is_none() && view.plan_limit.is_none() {
        groups.push(vec![seg("usage unknown", Tone::Quiet)]);
    }
    let noun = if view.total == 1 {
        "session"
    } else {
        "sessions"
    };
    groups.push(vec![seg(format!("{} {noun}", view.total), Tone::Text)]);
    // The keeper's session is not a ship, but its work and its questions count.
    let total: u64 = view.sessions().map(|s| u64::from(s.tokens_per_min)).sum();
    groups.push(vec![seg(rate_text(total), Tone::Text)]);
    let need = view
        .sessions()
        .filter(|s| s.activity.needs_attention())
        .count();
    let tone = if need > 0 { Tone::Alert } else { Tone::Text };
    groups.push(vec![seg(format!("{need} need you"), tone)]);
    if !view.hidden.is_empty() {
        groups.push(vec![seg(
            format!("+{} hidden", view.hidden.len()),
            Tone::Quiet,
        )]);
    }
    join(groups)
}

/// What a blocked session waits for, in one word.
#[must_use]
pub fn block_word(r: &BlockReason) -> &'static str {
    match r {
        BlockReason::Permission { .. } => "permission",
        BlockReason::Question => "question",
        BlockReason::Plan => "plan",
        BlockReason::Waiting => "waiting",
    }
}

/// Line one of the detail panel: a file shared with another session, then what the session is
/// doing, then its cold cache. A narrow panel cuts from the end, so a long command cannot hide
/// the warning; in an [`urgent`] state what the session waits for leads and the clash is last.
fn line_one(s: &Session, view: &FleetView, now_ms: u64, local: LocalTime) -> Vec<Seg> {
    let age = |since: u64| ago(now_ms.saturating_sub(since));
    let doing = s.doing.as_deref().map(tidy);
    let (text, tone) = match &s.activity {
        Activity::Working => (
            doing.map_or_else(|| "working".to_string(), |d| format!("working: {d}")),
            Tone::Text,
        ),
        Activity::Blocked { reason, .. } => match reason {
            BlockReason::Permission { tool } => (
                format!("wants {}", doing.unwrap_or_else(|| tidy(tool))),
                Tone::Alert,
            ),
            BlockReason::Question => (
                doing.map_or_else(|| "asks a question".to_string(), |d| format!("asks: {d}")),
                Tone::Alert,
            ),
            BlockReason::Plan => ("plan ready for approval".to_string(), Tone::Alert),
            BlockReason::Waiting => ("waiting for you".to_string(), Tone::Alert),
        },
        Activity::Done { since_ms } => (format!("finished {} ago", age(*since_ms)), Tone::Good),
        Activity::Anchored { since_ms } => (format!("idle {}", age(*since_ms)), Tone::Quiet),
        Activity::Error { message, .. } => (
            error_text(message).map_or_else(|| "error".to_string(), |m| format!("error: {m}")),
            Tone::Danger,
        ),
        Activity::Limited { resets_at_s, .. } => (
            format!(
                "limit{SEP}{}",
                reset_text(*resets_at_s, now_ms / 1000, local)
            ),
            Tone::Quiet,
        ),
    };
    let shared = clash::words(s, view, now_ms);
    let (ahead, behind) = if urgent(s) {
        (None, shared)
    } else {
        (shared, None)
    };
    let mut out = Vec::new();
    if let Some(words) = ahead {
        out.extend([words, seg(SEP, Tone::Dim)]);
    }
    out.push(seg(truncate(&text, MAX), tone));
    if let Some(c) = chill(s, now_ms) {
        out.push(seg(SEP, Tone::Dim));
        out.push(seg(cold::panel_text(&c), Tone::Bright));
    }
    if let Some(words) = behind {
        out.extend([seg(SEP, Tone::Dim), words]);
    }
    out
}

/// Whether what `s` waits for or failed at comes before anything else said of it: blocked, in
/// error or at its plan limit.
fn urgent(s: &Session) -> bool {
    matches!(
        s.activity,
        Activity::Blocked { .. } | Activity::Error { .. } | Activity::Limited { .. }
    )
}

/// The cold cache of `s` at `now_ms`, when its words are to be shown: never over the urgent
/// words of a blocked or errored session, nor over a plan limit, which no message can beat.
fn chill(s: &Session, now_ms: u64) -> Option<Cold> {
    cold::cold_of(s, now_ms).filter(|_| !urgent(s))
}

/// A token count as `120k`, or the plain count below a thousand.
fn short_count(n: u64) -> String {
    if n >= 1000 {
        format!("{}k", n / 1000)
    } else {
        format!("{n}")
    }
}

/// Tokens as `120k tokens`, or the plain count below a thousand.
fn tokens_text(n: u64) -> String {
    format!("{} tokens", short_count(n))
}

/// Line two of the detail panel: the facts that are known, joined with a dim separator.
fn line_two(s: &Session, view: &FleetView, now_ms: u64) -> Vec<Seg> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(c) = &s.context {
        // The percentage is known only with a point above zero, and then so is the point.
        parts.push(match (c.percent(), c.point_tokens) {
            (Some(p), Some(point)) => format!(
                "context {}/{} tokens ({p}%)",
                short_count(c.used_tokens),
                short_count(point)
            ),
            _ => format!("context {}", tokens_text(c.used_tokens)),
        });
    }
    // A working session at 0 says so; elsewhere 0 is the ordinary state and tells nothing.
    if s.tokens_per_min > 0 || s.activity == Activity::Working {
        parts.push(rate_text(s.tokens_per_min.into()));
    }
    match s.subagents {
        0 => {}
        1 => parts.push("1 subagent".to_string()),
        n => parts.push(format!("{n} subagents")),
    }
    if let Some(t) = s.turn_started_ms {
        parts.push(format!("turn {}", ago(now_ms.saturating_sub(t))));
    }
    parts.extend(s.branch.as_deref().map(tidy));
    parts.extend(s.model.as_deref().map(tidy));
    if let Some(p) = s.usage_share_pct {
        parts.push(format!("{p}% of usage"));
    }
    // A keeper ccworld launched may load none of the user's settings, hooks included, so a
    // restart would not help it (docs/decisions/0026).
    let launched = !view.keeper_adopted && view.keeper.as_ref().is_some_and(|k| k.id == s.id);
    if view.hooks_installed && !s.hooks_seen && !launched {
        parts.push("no hooks in this session: restart it to see when it is blocked".to_string());
    }
    join(
        parts
            .into_iter()
            .map(|p| vec![seg(truncate(&p, MAX), Tone::Text)])
            .collect(),
    )
}

/// The two lines of the detail panel for one session.
#[must_use]
pub fn detail_lines(
    s: &Session,
    view: &FleetView,
    now_ms: u64,
    local: LocalTime,
) -> (Vec<Seg>, Vec<Seg>) {
    (line_one(s, view, now_ms, local), line_two(s, view, now_ms))
}

/// Title and body of a desktop notification. Bodies name the tool, never the command, and never
/// quote a question: they may show on a lock screen.
#[must_use]
pub fn notice_text(n: &Notice, view: &FleetView, now_s: u64, local: LocalTime) -> (String, String) {
    let name = n
        .session_id
        .as_ref()
        .and_then(|id| view.session(id))
        .map_or_else(|| "a session".to_string(), |s| tidy(&s.name));
    match &n.kind {
        NoticeKind::Blocked(reason) => {
            let body = match reason {
                BlockReason::Permission { tool } => format!("permission: {}", tidy(tool)),
                BlockReason::Question => "question waiting".to_string(),
                BlockReason::Plan => "plan ready for approval".to_string(),
                BlockReason::Waiting => "waiting for you".to_string(),
            };
            (format!("{name} needs you"), body)
        }
        NoticeKind::Errored(message) => (
            format!("{name} stopped with an error"),
            error_text(message).unwrap_or_else(|| "see the session".to_string()),
        ),
        NoticeKind::PlanLimit(limit) => (
            "Plan limit reached".to_string(),
            reset_text(limit.resets_at_s, now_s, local),
        ),
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cold;
#[cfg(test)]
mod tests_countdown;
#[cfg(test)]
mod tests_dst;
#[cfg(test)]
mod tests_hours;
#[cfg(test)]
mod tests_keeper;
#[cfg(test)]
mod tests_rate;
