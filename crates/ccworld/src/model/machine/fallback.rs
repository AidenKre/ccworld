//! State rules that do not come from hooks: transcript lines that resolve a prompt, API errors
//! and the plan limit, the rules for a session with no hook events (R13) and the idle fallback
//! for one with them (R15), and the file-based approval of a permission prompt (R12: `waiting`
//! then `busy` clears the earliest open prompt when that is a permission). They run after the
//! hook rules of each poll.
//!
//! An API error is stale once the person or the model moved past it: a real prompt after it,
//! a turn that began after it, an event of the main agent at work after it, or a rest
//! (`Done`, `Anchored`) the session reached after it.
//! Without hooks a turn starts when the session file turned busy. Claude Code writes
//! bookkeeping lines after every error, so a newer line alone says nothing. Each error is
//! applied at most once: the same facts come back on every poll, long after the turn that
//! followed the error ended. A plan limit is the exception: it holds until its reset.
//!
//! Must not know: files, pixels, the terminal, the UI.

#[cfg(test)]
mod tests;

use super::ended::Ended;
use super::{Step, Tracker};
use crate::claude::sessions::{SessionFile, SessionStatus};
use crate::claude::transcript::{ApiError, QuotaHit, TranscriptFacts};
use crate::model::types::{Activity, BlockReason, PlanLimit, Transition};

/// How long a rate limit without a plan quota waits for a newer reply or prompt before it
/// counts as an error: Claude Code retries a plain rate limit by itself.
pub const RATE_LIMIT_SILENCE_MS: u64 = 60_000;
/// How long a session with hooks may sit idle while still `Working` before it is anchored: an
/// interrupt fires no `Stop`.
pub const IDLE_FALLBACK_MS: u64 = 5_000;

/// The longest a `Stop` is held while the file never stops saying busy: 600 s, Claude Code's
/// default timeout for a command hook (code.claude.com/docs/en/hooks, Timeouts), past which a
/// `Stop` hook left at the default has been cancelled.
pub const STOP_HOLD_MS: u64 = 600_000;

/// The error kind Claude Code names a rate limit with.
const RATE_LIMIT: &str = "rate_limit";

/// Applies the non-hook rules for one poll, after the hook rules, pushing any transition onto
/// `out`: `Errored` on entering an error, `PlanLimitHit` once per new reset time.
pub(super) fn apply(t: &mut Tracker, s: &Step, out: &mut Vec<Transition>) {
    if let Some(facts) = s.transcript {
        apply_transcript(t, s, facts, out);
    }
    apply_held_stop(t, s, out);
    apply_ended(t, s, out);
    apply_pending_rate_limit(t, s, out);
    if !t.saw_hooks {
        apply_no_hooks(t, s, out);
    }
    apply_approval(t, s, out);
    apply_idle_fallback(t, s, out);
    apply_limit_expiry(t, s.now_ms, out);
}

/// Decision 10: a real prompt, a denial or an interrupt after a main-agent prompt opened
/// resolves it. A subagent's prompt has no such line in the main transcript.
fn apply_transcript(t: &mut Tracker, s: &Step, facts: &TranscriptFacts, out: &mut Vec<Transition>) {
    if let Some(unblock) = facts.last_unblock_ms.filter(|u| *u > 0) {
        // A hook line older than the unblock can still land a poll late; it must not reopen.
        t.answers(&None).end(unblock);
        let before = t.blocks.len();
        t.close_blocks(unblock - 1, Option::is_none);
        if t.blocks.len() < before {
            t.settle(Activity::Working, out);
        }
    }
    let Some(err) = &facts.api_error else {
        return;
    };
    if t.error_handled_ms.is_some_and(|h| err.ts_ms <= h) {
        return;
    }
    if !is_current(t, s.file, facts, err) {
        t.error_handled_ms = Some(err.ts_ms);
        return;
    }
    match &err.quota {
        Some(quota) => hit_limit(t, quota, err.ts_ms, s.now_ms, out),
        None if err.kind == RATE_LIMIT => {
            // The transcript records the error its own StopFailure is waiting on: that one
            // stays hooked.
            t.rate_limit_hooked &= t.pending_rate_limit.is_some();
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
    // An open prompt holds the session, so the error waits for it to close. A plan limit
    // holds until its reset, so a quota is applied again on every poll and `hit_limit`
    // reports it once per reset time.
    if t.blocks.is_empty() && err.quota.is_none() {
        t.error_handled_ms = Some(err.ts_ms);
    }
}

/// Nothing newer than the error moved the session on: no real prompt, no turn begun (by hook
/// or by a busy status), no event of the main agent at work, and no `Done` or `Anchored` the
/// session reached after it. A plan limit holds until its reset however the session rested,
/// worked or what the status says, so none of those ends one.
fn is_current(t: &Tracker, file: &SessionFile, facts: &TranscriptFacts, err: &ApiError) -> bool {
    let after = |ms: u64| ms > err.ts_ms;
    let busy_since = file
        .status_updated_at_ms
        .filter(|_| file.status == Some(SessionStatus::Busy));
    // An API error fires `StopFailure`, never `Stop`, so only a hooked `Done` is a later
    // turn; without hooks the failed turn's own idle status can be read before its error.
    // Without hooks `Anchored` is ccworld's start, which only outlasts a plain rate limit:
    // that one is retried, and errs only after a silent minute.
    let rested = err.quota.is_none()
        && (t.held_stop_ms.is_some_and(after)
            || match t.activity {
                Activity::Done { since_ms } => t.saw_hooks && after(since_ms),
                Activity::Background { since_ms, .. } => after(since_ms),
                Activity::Anchored { since_ms } | Activity::CutOff { since_ms } => {
                    (t.saw_hooks || err.kind == RATE_LIMIT) && after(since_ms)
                }
                _ => false,
            });
    !rested
        && !facts.last_unblock_ms.is_some_and(after)
        && !t.turn_start.is_some_and(after)
        && (err.quota.is_some() || !t.worked_ms.is_some_and(after))
        // Without hooks the busy status still starts a turn after the limit (R13), in the same
        // poll or a later one alike.
        && (err.quota.is_some() || !busy_since.is_some_and(after))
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
    // A lifted limit still explains the StopFailure that is waiting on it.
    t.pending_rate_limit = None;
    if now_ms >= reset_ms(quota.resets_at_s) {
        return;
    }
    if t.plan_limit.as_ref().map(|l| l.resets_at_s) != Some(quota.resets_at_s) {
        let limit = PlanLimit {
            window: quota.window.clone(),
            resets_at_s: quota.resets_at_s,
            hit_ms: quota.hit_ms,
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

/// Decision 0197: a held `Stop` is dropped when the transcript or the file shows the turn go
/// on or a new one, and becomes `Done`, dated at the `Stop`, once the file says anything but
/// busy or [`STOP_HOLD_MS`] has passed.
fn apply_held_stop(t: &mut Tracker, s: &Step, out: &mut Vec<Transition>) {
    let Some(stop_ms) = t.held_stop_ms else {
        return;
    };
    if went_on(s, stop_ms) {
        t.held_stop_ms = None;
    } else if s.file.status != Some(SessionStatus::Busy)
        || s.now_ms >= stop_ms.saturating_add(STOP_HOLD_MS)
    {
        t.settle(Activity::Done { since_ms: stop_ms }, out);
    }
}

/// Whether the transcript or the file shows the turn that ended at `end_ms` go on, or a new
/// one. Only a reply counts in the transcript: Claude Code writes bookkeeping lines after a
/// turn's end, and a new prompt is told by its hook and the busy status.
fn went_on(s: &Step, end_ms: u64) -> bool {
    let after = |ms: u64| ms > end_ms;
    let spoke = s
        .transcript
        .is_some_and(|f| f.output.last().is_some_and(|(ts, _)| after(*ts)));
    let began = matches!(
        s.file.status,
        Some(SessionStatus::Busy | SessionStatus::Waiting)
    ) && s.file.status_updated_at_ms.is_some_and(after);
    spoke || began
}

/// Decision 0198: a turn that ended with background work is over once the session goes on. The
/// file stays busy while agents run, so one that turns idle after the end and stays so says
/// they are gone without having woken the session. It says nothing about a shell.
fn apply_ended(t: &mut Tracker, s: &Step, out: &mut Vec<Transition>) {
    let Some(ended) = t.shown_ended() else {
        return;
    };
    if went_on(s, ended.since_ms) {
        t.wake(out);
        return;
    }
    let idle_ms = s.file.status_updated_at_ms.filter(|updated| {
        s.file.status == Some(SessionStatus::Idle)
            && *updated > ended.since_ms
            && t.last_event_ms.is_none_or(|e| e <= *updated)
            && s.now_ms >= updated.saturating_add(IDLE_FALLBACK_MS)
    });
    let Some(idle_ms) = idle_ms.filter(|_| ended.agents > 0) else {
        return;
    };
    t.agents.clear();
    if ended.tasks > 0 {
        t.ended = Some(Ended { agents: 0, ..ended });
        t.settle(Activity::Working, out);
    } else {
        t.settle(Activity::Done { since_ms: idle_ms }, out);
    }
}

/// Spec R14: a rate limit without a quota is an error only once a minute passes with no newer
/// reply (the retry went on) or prompt (the person moved on). System lines do not count.
fn apply_pending_rate_limit(t: &mut Tracker, s: &Step, out: &mut Vec<Transition>) {
    let Some(ts_ms) = t.pending_rate_limit else {
        return;
    };
    let moved_on = s.transcript.is_some_and(|f| {
        let reply = f.output.last().is_some_and(|(ts, _)| *ts > ts_ms);
        reply || f.last_unblock_ms.is_some_and(|u| u > ts_ms)
    });
    // Any state that began after the rate limit and is not Working (a turn end, a newer error,
    // a restarted session) means the person or the session moved on.
    let since = t.activity.since_ms().max(t.held_stop_ms);
    let settled = since.is_some_and(|since| since > ts_ms);
    if moved_on || settled || matches!(t.activity, Activity::Limited { .. }) {
        t.pending_rate_limit = None;
    } else if s.now_ms >= ts_ms.saturating_add(RATE_LIMIT_SILENCE_MS) {
        t.pending_rate_limit = None;
        if t.rate_limit_hooked {
            t.close_blocks(ts_ms, |_| true);
        }
        let next = Activity::Error {
            message: RATE_LIMIT.to_owned(),
            since_ms: ts_ms,
        };
        t.settle(next, out);
    }
}

/// Spec R13, for a session that has sent no hook event: the session file's status and the
/// transcript's turn ends drive it. It is `Blocked` only while the file says `waiting`, and
/// then of unknown kind, since nothing else says what it waits for.
fn apply_no_hooks(t: &mut Tracker, s: &Step, out: &mut Vec<Transition>) {
    let updated = s.file.status_updated_at_ms;
    apply_waiting(t, s, out);
    if s.file.status == Some(SessionStatus::Busy)
        && t.activity != Activity::Working
        && updated.is_some_and(|u| is_new_busy(t, u))
    {
        t.settle(Activity::Working, out);
        t.turn_start = updated;
    }
    t.status_seen_ms = t.status_seen_ms.max(updated);
    if t.activity != Activity::Working {
        return;
    }
    let start = *t.turn_start.get_or_insert(updated.unwrap_or(s.now_ms));
    // As with `idle_prompt` under hooks, a rate limit holds the turn open for its minute.
    if t.pending_rate_limit.is_some() {
        return;
    }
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

/// The `waiting` status opens a block of unknown kind; the next busy status ends it as a new
/// turn and the next idle status as a finished one. An error or a plan limit is not replaced.
fn apply_waiting(t: &mut Tracker, s: &Step, out: &mut Vec<Transition>) {
    let updated = s.file.status_updated_at_ms;
    let blocked = matches!(
        t.activity,
        Activity::Blocked {
            reason: BlockReason::Waiting,
            ..
        }
    );
    match s.file.status {
        Some(SessionStatus::Waiting)
            if matches!(
                t.activity,
                Activity::Working
                    | Activity::Anchored { .. }
                    | Activity::CutOff { .. }
                    | Activity::Done { .. }
            ) && is_new_status(t, updated) =>
        {
            t.enter_waiting(updated.unwrap_or(s.now_ms), out);
        }
        Some(SessionStatus::Busy) if blocked => {
            t.settle(Activity::Working, out);
        }
        Some(SessionStatus::Idle) if blocked => {
            let since_ms = updated.unwrap_or(s.now_ms);
            t.settle(Activity::Done { since_ms }, out);
        }
        _ => {}
    }
}

/// Whether a status changed at `updated_ms` is newer than the last one read; a status with no
/// time is taken as new. Without this a wait the person already saw would open again after a
/// plan limit lifted.
fn is_new_status(t: &Tracker, updated_ms: Option<u64>) -> bool {
    updated_ms.is_none_or(|u| t.status_seen_ms.is_none_or(|seen| u > seen))
}

/// A busy status changed at `updated_ms` starts a new turn when it changed after the state's
/// own time, if that time is evidence (a turn end, an idle change, an error): a status newer
/// than that is not the ended turn's own. An `Anchored` time is a poll or a visit, so there
/// the status must instead be newer than the one last read, since the person can look between
/// typing a prompt and the status read that shows it.
fn is_new_busy(t: &Tracker, updated_ms: u64) -> bool {
    match &t.activity {
        Activity::Anchored { .. } | Activity::CutOff { .. } => {
            t.status_seen_ms.is_none_or(|seen| updated_ms > seen)
        }
        a => a.since_ms().is_some_and(|since| updated_ms > since),
    }
}

/// Spec R12, owner-delegated default of 2026-12-06: with hooks, the file going from `waiting`
/// to `busy` after a permission prompt opened is Claude Code's own sign that it was approved,
/// and a long tool would otherwise show as blocked until its `PostToolUse`. A `waiting` must
/// have been read first, so a busy status that merely moves on while the hook line waits to
/// be read clears nothing. Questions and plans wait for an answer, not an approval, so a flip
/// while one of them has waited longest clears no permission opened after it.
fn apply_approval(t: &mut Tracker, s: &Step, out: &mut Vec<Transition>) {
    let updated = s.file.status_updated_at_ms;
    if s.file.status == Some(SessionStatus::Waiting) {
        t.waiting_seen_ms = t.waiting_seen_ms.max(updated);
    }
    let Some(busy_ms) = updated.filter(|_| s.file.status == Some(SessionStatus::Busy)) else {
        return;
    };
    if !t.saw_hooks || t.waiting_seen_ms.is_none_or(|w| w > busy_ms) {
        return;
    }
    // One flip ends one `waiting`, whatever it was for: a later busy status needs a new one.
    t.waiting_seen_ms = None;
    // One flip approves one prompt, the one that has waited longest; a second dialog queued
    // behind it needs its own `waiting` and `busy`, or it would be hidden while it waits. When
    // that is a question or a plan, the flip was not an approval and clears nothing.
    let earliest = (t.blocks.iter().enumerate())
        .filter(|(_, b)| b.since_ms < busy_ms)
        .min_by_key(|(_, b)| b.since_ms)
        .filter(|(_, b)| matches!(b.reason, BlockReason::Permission { .. }))
        .map(|(i, _)| i);
    let Some(i) = earliest else {
        return;
    };
    let cleared = t.blocks.remove(i);
    // The line of a prompt that lands a poll after its approval must not open it again.
    t.answers(&cleared.agent).add_call(cleared.call, busy_ms);
    t.settle(Activity::Working, out);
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
        && t.settle(Activity::Anchored { since_ms: now_ms }, out)
    {
        t.lifted_ms = Some(reset_ms(resets_at_s));
    }
}

/// A reset time in seconds as milliseconds, saturating.
fn reset_ms(resets_at_s: u64) -> u64 {
    resets_at_s.saturating_mul(1000)
}
