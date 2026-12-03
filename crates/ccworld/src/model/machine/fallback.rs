//! State rules that do not come from hooks: transcript lines that resolve a prompt, API errors
//! and the plan limit, the rules for a session with no hook events (R13) and the idle fallback
//! for one with them (R15). They run after the hook rules of each poll.
//!
//! A turn's start is the reference for staleness: an API error older than the running turn
//! belongs to an earlier one. Without hooks the turn starts when the session file turned busy.
//!
//! Must not know: files, pixels, the terminal, the UI.

#[cfg(test)]
mod tests;

use super::{Step, Tracker};
use crate::claude::sessions::SessionStatus;
use crate::claude::transcript::{ApiError, QuotaHit, TranscriptFacts};
use crate::model::types::{Activity, PlanLimit, Transition};

/// How long a rate limit without a plan quota waits for a newer transcript line before it
/// counts as an error: Claude Code retries a plain rate limit by itself.
pub const RATE_LIMIT_SILENCE_MS: u64 = 60_000;
/// How long a session with hooks may sit idle while still `Working` before it is anchored: an
/// interrupt fires no `Stop`.
pub const IDLE_FALLBACK_MS: u64 = 5_000;

/// The error kind Claude Code names a rate limit with.
const RATE_LIMIT: &str = "rate_limit";

/// Applies the non-hook rules for one poll, after the hook rules, pushing any transition onto
/// `out`: `Errored` on entering an error, `PlanLimitHit` once per new reset time.
pub(super) fn apply(t: &mut Tracker, s: &Step, out: &mut Vec<Transition>) {
    if let Some(facts) = s.transcript {
        apply_transcript(t, facts, s.now_ms, out);
    }
    apply_pending_rate_limit(t, s, out);
    if !t.saw_hooks {
        apply_no_hooks(t, s, out);
    }
    apply_idle_fallback(t, s, out);
    apply_limit_expiry(t, s.now_ms, out);
}

/// Decision 10: a real prompt, a denial or an interrupt after a main-agent prompt opened
/// resolves it. A subagent's prompt has no such line in the main transcript.
fn apply_transcript(
    t: &mut Tracker,
    facts: &TranscriptFacts,
    now_ms: u64,
    out: &mut Vec<Transition>,
) {
    if let Some(unblock) = facts.last_unblock_ms.filter(|u| *u > 0) {
        // A hook line older than the unblock can still land a poll late; it must not reopen.
        t.answers(&None).end(unblock);
        let before = t.blocks.len();
        t.close_blocks(unblock - 1, Option::is_none);
        if t.blocks.len() < before {
            t.settle(Activity::Working, out);
        }
    }
    if let Some(err) = &facts.api_error
        && is_current(t, facts, err)
    {
        match &err.quota {
            Some(quota) => hit_limit(t, quota, err.ts_ms, now_ms, out),
            None if err.kind == RATE_LIMIT => {
                t.pending_rate_limit = Some(err.ts_ms);
            }
            None => {
                let next = Activity::Error {
                    message: err.kind.clone(),
                    since_ms: err.ts_ms,
                };
                t.settle(next, out);
            }
        }
    }
}

/// The error is still the transcript's newest line and is not older than the running turn,
/// so it speaks for the session now rather than for a turn the person has moved past.
fn is_current(t: &Tracker, facts: &TranscriptFacts, err: &ApiError) -> bool {
    facts.last_line_ms.is_none_or(|l| l <= err.ts_ms) && t.turn_start.is_none_or(|s| s <= err.ts_ms)
}

/// Decision 11: a plan limit is `Limited`, not an error, and is reported once per reset time.
/// A limit that has already lifted is old news.
fn hit_limit(
    t: &mut Tracker,
    quota: &QuotaHit,
    ts_ms: u64,
    now_ms: u64,
    out: &mut Vec<Transition>,
) {
    if now_ms >= reset_ms(quota.resets_at_s) {
        return;
    }
    t.pending_rate_limit = None;
    if t.plan_limit.as_ref().map(|l| l.resets_at_s) != Some(quota.resets_at_s) {
        let limit = PlanLimit {
            window: quota.window.clone(),
            resets_at_s: quota.resets_at_s,
        };
        t.plan_limit = Some(limit.clone());
        out.push(Transition::PlanLimitHit {
            limit,
            since_ms: ts_ms,
        });
    }
    let next = Activity::Limited {
        resets_at_s: quota.resets_at_s,
        since_ms: ts_ms,
    };
    t.settle(next, out);
}

/// Spec R14: a rate limit without a quota is an error only once the transcript has stayed
/// silent for a minute; any newer line means the retry went on.
fn apply_pending_rate_limit(t: &mut Tracker, s: &Step, out: &mut Vec<Transition>) {
    let Some(ts_ms) = t.pending_rate_limit else {
        return;
    };
    let newer_line = s
        .transcript
        .and_then(|f| f.last_line_ms)
        .is_some_and(|l| l > ts_ms);
    if newer_line || matches!(t.activity, Activity::Limited { .. }) {
        t.pending_rate_limit = None;
    } else if s.now_ms >= ts_ms.saturating_add(RATE_LIMIT_SILENCE_MS) {
        t.pending_rate_limit = None;
        let next = Activity::Error {
            message: RATE_LIMIT.to_owned(),
            since_ms: ts_ms,
        };
        t.settle(next, out);
    }
}

/// Spec R13, for a session that has sent no hook event: the session file's status and the
/// transcript's turn ends drive it. It is never `Blocked`, since nothing says so.
fn apply_no_hooks(t: &mut Tracker, s: &Step, out: &mut Vec<Transition>) {
    let updated = s.file.status_updated_at_ms;
    // A busy status no newer than the current state is the turn that state already ended, and
    // one without a time cannot be told from it. `Working` has no time, so it never matches.
    let new_busy = updated
        .zip(t.activity.since_ms())
        .is_some_and(|(u, since)| u > since);
    if s.file.status == Some(SessionStatus::Busy) && new_busy {
        t.settle(Activity::Working, out);
        t.turn_start = Some(updated.unwrap_or(s.now_ms));
    }
    if t.activity != Activity::Working {
        return;
    }
    let start = *t.turn_start.get_or_insert(updated.unwrap_or(s.now_ms));
    let turn_end = s
        .transcript
        .and_then(|f| f.last_turn_end_ms)
        .filter(|end| *end > start);
    if let Some(end) = turn_end {
        t.settle(Activity::Done { since_ms: end }, out);
    } else if s.file.status == Some(SessionStatus::Idle) {
        let since_ms = updated.unwrap_or(s.now_ms);
        t.settle(Activity::Done { since_ms }, out);
    }
}

/// Spec R15: with hooks, an interrupt fires no `Stop`, so a session the file has shown idle
/// for a while, with no event since, is anchored. A pending rate limit has its own wait.
fn apply_idle_fallback(t: &mut Tracker, s: &Step, out: &mut Vec<Transition>) {
    if !t.saw_hooks
        || t.activity != Activity::Working
        || t.pending_rate_limit.is_some()
        || s.file.status != Some(SessionStatus::Idle)
    {
        return;
    }
    let Some(updated) = s.file.status_updated_at_ms else {
        return;
    };
    let quiet = t.last_event_ms.is_none_or(|e| e <= updated);
    if quiet && s.now_ms >= updated.saturating_add(IDLE_FALLBACK_MS) {
        t.settle(Activity::Anchored { since_ms: s.now_ms }, out);
    }
}

/// Decision 11: once the reset time passes, the limit is gone and a `Limited` session rests.
fn apply_limit_expiry(t: &mut Tracker, now_ms: u64, out: &mut Vec<Transition>) {
    if t.plan_limit
        .as_ref()
        .is_some_and(|l| now_ms >= reset_ms(l.resets_at_s))
    {
        t.plan_limit = None;
    }
    if let Activity::Limited { resets_at_s, .. } = t.activity
        && now_ms >= reset_ms(resets_at_s)
    {
        t.settle(Activity::Anchored { since_ms: now_ms }, out);
    }
}

fn reset_ms(resets_at_s: u64) -> u64 {
    resets_at_s.saturating_mul(1000)
}
