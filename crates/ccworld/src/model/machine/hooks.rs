//! State rules driven by hook events.
//!
//! A block clears only on evidence that its prompt resolved: the blocked call's own result,
//! a new prompt, the end of the turn or a new session. Events that merely show the session
//! is busy (a subagent starting, a compaction) leave a block standing, because a parallel
//! subagent can be busy while another waits.
//!
//! Must not know: files, pixels, the terminal, the UI.

use super::Tracker;
use crate::events::EventLine;
use crate::model::types::{Activity, BlockReason, Transition};

/// Applies one event to the tracker, pushing any transition it causes onto `out`.
pub(super) fn apply(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    t.saw_hooks = true;
    match ev.event.as_str() {
        "PermissionRequest" => permission_request(t, ev, out),
        "PreToolUse" => {
            if let Some(reason) = prompt_reason(ev.tool.as_deref()) {
                t.enter_block(reason, ev, out);
            }
        }
        "Notification" => notification(t, ev, out),
        "PostToolUse" | "PostToolUseFailure" => post_tool_use(t, ev, out),
        "UserPromptSubmit" => {
            if t.leave(Activity::Working, ev.ts_ms, out) {
                t.turn_start = Some(ev.ts_ms);
                t.doing = None;
                t.pending_rate_limit = None;
            }
        }
        "SubagentStart" | "SubagentStop" => subagent(t, ev, out),
        "PreCompact" | "SessionStart" => session(t, ev, out),
        "Stop" | "StopFailure" => stop(t, ev, out),
        _ => {}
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
/// that hook was missed.
fn notification(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    match ev.note.as_deref() {
        Some("permission_prompt") if !t.is_blocked() => {
            let reason = BlockReason::Permission {
                tool: "permission".to_owned(),
            };
            t.enter_block(reason, ev, out);
        }
        Some("idle_prompt") if t.activity == Activity::Working => {
            t.leave(Activity::Done { since_ms: ev.ts_ms }, ev.ts_ms, out);
        }
        _ => {}
    }
}

fn post_tool_use(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    if t.block.as_ref().is_some_and(|b| !b.resolved_by(ev)) {
        return;
    }
    if t.leave(Activity::Working, ev.ts_ms, out) {
        t.doing = ev.tool.as_ref().map(|tool| match &ev.detail {
            Some(d) => format!("{tool} {d}"),
            None => tool.clone(),
        });
    }
}

fn subagent(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    let Some(agent) = &ev.agent_id else { return };
    if ev.event == "SubagentStop" {
        t.agents.remove(agent);
        return;
    }
    t.agents.insert(agent.clone());
    if !t.is_blocked() {
        t.leave(Activity::Working, ev.ts_ms, out);
    }
}

/// Compaction is work in progress; any other session start is a fresh, idle session.
fn session(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    if ev.event == "PreCompact" || ev.source.as_deref() == Some("compact") {
        if !t.is_blocked() {
            t.leave(Activity::Working, ev.ts_ms, out);
        }
    } else if t.leave(Activity::Anchored { since_ms: ev.ts_ms }, ev.ts_ms, out) {
        t.agents.clear();
    }
}

fn stop(t: &mut Tracker, ev: &EventLine, out: &mut Vec<Transition>) {
    if ev.event == "StopFailure" {
        match ev.error.as_deref() {
            Some("rate_limit") => t.pending_rate_limit = Some(ev.ts_ms),
            other => {
                let message = other.unwrap_or("error").to_owned();
                let next = Activity::Error {
                    message,
                    since_ms: ev.ts_ms,
                };
                t.leave(next, ev.ts_ms, out);
            }
        }
    } else if ev.background_tasks > 0 {
        // Background subagents outlive the turn, so a subagent's block can outlive it too.
        if t.block.as_ref().is_none_or(|b| b.agent.is_none()) {
            t.leave(Activity::Working, ev.ts_ms, out);
        }
    } else if t.leave(Activity::Done { since_ms: ev.ts_ms }, ev.ts_ms, out) {
        t.agents.clear();
    }
}
