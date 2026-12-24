//! State rules driven by hook events.
//!
//! An interrupt ends the main turn without a `Stop`; its own hook rests the session at once,
//! where the idle fallback would wait for the session file. Where it cannot tell that the session
//! stopped, it leaves the session to that fallback.
//!
//! Prompts are held per agent, and one closes only on evidence that it resolved: the blocked
//! call's own result, its agent stopping, a new prompt, the end of the turn or a new session.
//! The session file turning `busy` after `waiting` also closes a permission prompt, in `fallback`.
//! Events that merely show the session is busy (a subagent starting, a compaction) leave a
//! prompt open, because a parallel subagent can be busy while another waits.
//!
//! Must not know: files, pixels, the terminal, the UI.

use super::ended::Ended;
use super::{Answers, Tracker};
use crate::claude::sessions::{SessionFile, SessionStatus};
use crate::events::EventLine;
use crate::events::name::HookEvent;
use crate::model::types::{Activity, BlockReason, Transition};

/// How close before its `Interrupt` a prompt is taken as the next one, queued behind the turn
/// that `Esc` ended (docs/decisions/0171).
const QUEUED_PROMPT_MS: u64 = 500;

/// How far before its `Interrupt` a line can be and still be the interrupted turn's. A turn
/// ends within seconds of its last line, so a minute covers any late landing; past it the line
/// is taken as later work, which keeps a clock that stepped back from hiding the session.
const INTERRUPT_WINDOW_MS: u64 = 60_000;

/// Applies one event to the tracker, pushing any transition it causes onto `out`.
pub(super) fn apply(
    t: &mut Tracker,
    file: &SessionFile,
    ev: &EventLine,
    out: &mut Vec<Transition>,
) {
    t.saw_hooks = true;
    // The idle fallback waits for a status no older than the newest line. Counted here, an
    // interrupt that rests nothing would hold the fallback off for good.
    if ev.event != HookEvent::Interrupt {
        t.last_event_ms = Some(t.last_event_ms.unwrap_or(0).max(ev.ts_ms));
    }
    if shows_main_working(ev) {
        t.worked_ms = t.worked_ms.max(Some(ev.ts_ms));
    }
    match ev.event {
        HookEvent::PermissionRequest => permission_request(t, ev, out),
        HookEvent::PreToolUse => {
            if let Some(reason) = prompt_reason(ev.tool.as_deref()) {
                t.enter_block(reason, ev, out);
            }
        }
        HookEvent::Notification => notification(t, ev, out),
        HookEvent::PostToolUse | HookEvent::PostToolUseFailure => post_tool_use(t, ev, out),
        HookEvent::UserPromptSubmit => user_prompt(t, ev, out),
        HookEvent::SubagentStart | HookEvent::SubagentStop => subagent(t, ev, out),
        HookEvent::PreCompact | HookEvent::SessionStart => session(t, ev, out),
        HookEvent::Stop | HookEvent::StopFailure => stop(t, file, ev, out),
        HookEvent::Interrupt => interrupt(t, ev, out),
        HookEvent::SessionEnd | HookEvent::PostCompact | HookEvent::Other(_) => {}
    }
}

/// Owner decision 2026-12-07 (R16): an event that shows the main agent at work. A subagent's
/// own results do not: one can run on in the background after the main turn failed.
fn shows_main_working(ev: &EventLine) -> bool {
    match ev.event {
        HookEvent::PostToolUse | HookEvent::PostToolUseFailure => ev.agent_id.is_none(),
        HookEvent::SubagentStart | HookEvent::PreCompact => true,
        HookEvent::SessionStart => ev.source.as_deref() == Some("compact"),
        _ => false,
    }
}

/// The tools whose very call is a prompt to the person.
fn prompt_reason(tool: Option<&str>) -> Option<BlockReason> {
    match tool {
        Some("AskUserQuestion") => Some(BlockReason::Question),
        Some("ExitPlanMode") => Some(BlockReason::Plan),
        _ => None,
    }
}

fn permission_request(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    let reason = prompt_reason(ev.tool.as_deref()).unwrap_or_else(|| BlockReason::Permission {
        tool: ev.tool.clone().unwrap_or_else(|| "permission".to_owned()),
    });
    t.enter_block(reason, ev, out);
}

/// `permission_prompt` arrives seconds after `PermissionRequest`, so it only stands in when
/// that hook was missed. A plan limit also goes idle; that is the transcript rules' call.
fn notification(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    match ev.note.as_deref() {
        Some("permission_prompt") if t.blocks.is_empty() => {
            let reason = BlockReason::Permission {
                tool: "permission".to_owned(),
            };
            t.enter_block(reason, ev, out);
        }
        Some("idle_prompt")
            if t.activity == Activity::Working
                && t.pending_rate_limit.is_none()
                && !predates_end(t, ev) =>
        {
            let since_ms = t.held_stop_ms.unwrap_or(ev.ts_ms);
            t.settle(Activity::Done { since_ms }, out);
        }
        _ => {}
    }
}

fn post_tool_use(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    t.answers(&ev.agent_id).add_result(ev);
    // A result stamped before the Done or Error it lands after landed a poll late; in time
    // order it came first, and Done and Error clear only by a visit or by new work (R12,
    // R16). Only the state is asked: a Stop with background tasks ends no turn, so an
    // answer to a prompt it left open must still clear it.
    if predates_end(t, ev) {
        return;
    }
    // Work of the interrupted turn landing late. An open prompt is a subagent's, which outlives
    // the interrupt and may be answered by this very result.
    if t.blocks.is_empty() && predates_interrupt(t, ev.ts_ms) {
        return;
    }
    // A notice block names no tool, so any result of its agent resolves it; the call's own
    // block comes first, or that block would wait on a result already spent.
    let own = |b: &super::Block| b.call.tool.is_some() && b.resolved_by(ev);
    if let Some(i) = t
        .blocks
        .iter()
        .position(own)
        .or_else(|| t.blocks.iter().position(|b| b.resolved_by(ev)))
    {
        t.blocks.remove(i);
    }
    if ev.agent_id.is_none() {
        t.ended = None;
    }
    if t.settle(Activity::Working, out) && t.activity == Activity::Working {
        t.doing = ev.tool.as_ref().map(|tool| match &ev.detail {
            Some(d) => format!("{tool} {d}"),
            None => tool.clone(),
        });
    }
}

/// R12 orders events by time: a line stamped before the turn's end or the error came before
/// it, so it is no sign the session works again (R16).
fn predates_end(t: &Tracker, ev: &EventLine) -> bool {
    t.held_stop_ms.is_some_and(|stop| ev.ts_ms < stop)
        || matches!(
            t.activity,
            Activity::Done { since_ms }
                | Activity::Background { since_ms, .. }
                | Activity::Error { since_ms, .. }
                if ev.ts_ms < since_ms
        )
}

/// Stamped just before the interrupt that ended a turn, so no sign the session works again. A
/// line stamped further back is later work: the wall clock can step back after an interrupt, and
/// a line from after the step would otherwise stay ignored until the clock passed the interrupt.
fn predates_interrupt(t: &Tracker, ts_ms: u64) -> bool {
    t.interrupted_ms
        .is_some_and(|interrupt| ts_ms < interrupt && interrupt - ts_ms <= INTERRUPT_WINDOW_MS)
}

fn user_prompt(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    // A queued prompt's line can land after the interrupt it was stamped just before.
    let interrupted = predates_interrupt(t, ev.ts_ms.saturating_add(QUEUED_PROMPT_MS));
    if interrupted || predates_end(t, ev) {
        return;
    }
    t.close_blocks(ev.ts_ms, Option::is_none);
    if t.has_block(&None) {
        return;
    }
    t.ended = None;
    t.turn_start = Some(ev.ts_ms);
    t.prompted_ms = Some(ev.ts_ms);
    t.pending_rate_limit = None;
    if t.settle(Activity::Working, out) {
        t.doing = None;
    }
}

/// A stopped subagent waits on nothing, whether or not its prompt was answered.
fn subagent(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    let Some(agent) = &ev.agent_id else { return };
    if ev.event == HookEvent::SubagentStart {
        // A start older than the stop of the same subagent came after it, in time order.
        let stopped_later = t
            .answered
            .get(&ev.agent_id)
            .and_then(|a| a.ended_ms)
            .is_some_and(|end| ev.ts_ms < end);
        if predates_end(t, ev) || stopped_later {
            return;
        }
        t.agents.insert(agent.clone());
        t.settle(Activity::Working, out);
        return;
    }
    t.agents.remove(agent);
    // Its end covers every older line of it, so its results need no remembering.
    let ended = Answers {
        ended_ms: Some(ev.ts_ms),
        ..Answers::default()
    };
    t.answered.insert(ev.agent_id.clone(), ended);
    if t.has_block(&ev.agent_id) {
        t.close_blocks(ev.ts_ms, |a| a == &ev.agent_id);
        t.settle(Activity::Working, out);
    }
}

/// Compaction is work in progress; any other session start is a fresh, idle session.
fn session(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    if predates_end(t, ev) {
        return;
    }
    if ev.event == HookEvent::PreCompact || ev.source.as_deref() == Some("compact") {
        if !predates_interrupt(t, ev.ts_ms) {
            if ev.agent_id.is_none() {
                t.ended = None;
            }
            t.settle(Activity::Working, out);
        }
        return;
    }
    t.close_blocks(ev.ts_ms, |_| true);
    if t.settle(Activity::Anchored { since_ms: ev.ts_ms }, out) {
        t.agents.clear();
        t.answered.clear();
    }
}

fn stop(t: &mut Tracker, file: &SessionFile, ev: &EventLine, out: &mut Vec<Transition>) {
    if ev.event == HookEvent::StopFailure && ev.error.as_deref() == Some("rate_limit") {
        if !predates_end(t, ev) {
            t.held_stop_ms = None;
            t.wake(out);
        }
        t.pending_rate_limit = Some(ev.ts_ms);
        t.rate_limit_hooked = true;
        return;
    }
    // The poll's transcript rules put the plan limit back at once only while the session is
    // Limited; after a newer turn the quota is old and a real error must show. An error here
    // would be notified (R50) for a state that is never shown.
    if ev.event == HookEvent::StopFailure && matches!(t.activity(), Activity::Limited { .. }) {
        return;
    }
    t.answers(&None).end(ev.ts_ms);
    if predates_end(t, ev) {
        return;
    }
    if ev.event == HookEvent::StopFailure {
        let message = ev
            .error
            .clone()
            .filter(|e| !e.trim().is_empty())
            .unwrap_or_else(|| "error".to_owned());
        t.close_blocks(ev.ts_ms, |_| true);
        t.settle(
            Activity::Error {
                message,
                since_ms: ev.ts_ms,
            },
            out,
        );
    } else if ev.background_tasks > 0 {
        // Background subagents outlive the turn, so their prompts can outlive it too.
        t.close_blocks(ev.ts_ms, Option::is_none);
        let tasks = ev.background_jobs.min(ev.background_tasks);
        let agents = ev.background_tasks - tasks;
        if agents == 0 {
            t.agents.clear();
        }
        t.ended = Some(Ended {
            since_ms: ev.ts_ms,
            agents,
            tasks,
            seen: false,
        });
        t.settle(Activity::Working, out);
    } else {
        t.close_blocks(ev.ts_ms, |_| true);
        // Busy since before the `Stop`: the turn's `Stop` hooks may still be running. A plan
        // limit holds however the turn ends, so there is nothing to wait for.
        let hold = file.status == Some(SessionStatus::Busy)
            && file.status_updated_at_ms.is_some_and(|u| u <= ev.ts_ms)
            && !matches!(t.activity, Activity::Limited { .. });
        let next = if hold {
            Activity::Working
        } else {
            Activity::Done { since_ms: ev.ts_ms }
        };
        let prompted = t.prompted_ms;
        if t.settle(next, out) {
            t.held_stop_ms = hold.then_some(ev.ts_ms);
            // Only a `Stop` ends a turn at a known time, and a held one keeps it for its `Done`.
            t.turn = prompted.map(|start| (start, ev.ts_ms));
            t.agents.clear();
            // The turn's end covers every older line, so its calls need no remembering.
            t.answered.clear();
            t.answers(&None).end(ev.ts_ms);
        }
    }
}

/// Spec R15 anchors an interrupted turn: the idle fallback does it once the file has shown idle
/// for a while, and this hook does it at once. Only a turn still running or waiting on the person
/// ends; an error, a plan limit or a rest stays, and so does a turn or work that began after the
/// interrupt, whose line landed a poll late. A subagent's open prompt keeps the session blocked,
/// as it does for the fallback.
///
/// It does nothing at all while a subagent runs, which `Esc` does not stop, or when a prompt came
/// within [`QUEUED_PROMPT_MS`] before it: a queued message starts the next turn at once.
fn interrupt(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    if ev.agent_id.is_some() || !t.agents.is_empty() {
        return;
    }
    let near = ev.ts_ms.saturating_sub(QUEUED_PROMPT_MS)..=ev.ts_ms;
    if t.turn_start.is_some_and(|start| near.contains(&start)) {
        return;
    }
    t.interrupted_ms = t.interrupted_ms.max(Some(ev.ts_ms));
    // A main-agent prompt line older than the interrupt can still land a poll late.
    t.answers(&None).end(ev.ts_ms);
    let later = t
        .turn_start
        .max(t.worked_ms)
        .max(t.held_stop_ms)
        .is_some_and(|ms| ms > ev.ts_ms);
    if later || !matches!(t.activity, Activity::Working | Activity::Blocked { .. }) {
        return;
    }
    t.close_blocks(ev.ts_ms, Option::is_none);
    t.settle(Activity::Anchored { since_ms: ev.ts_ms }, out);
}
