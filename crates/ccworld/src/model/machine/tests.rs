use std::path::PathBuf;

use super::tests_ended::agents_out;
use super::tests_parallel::{A1, A2_EDIT, A2_EDIT_DONE};
use super::{Step, Tracker};
use crate::claude::sessions::{SessionFile, SessionStatus};
use crate::events::EventLine;
use crate::model::types::{Activity, BlockReason, Transition};

const ID: &str = "s1";
pub(super) const BUSY: bool = true;
pub(super) const IDLE: bool = false;
pub(super) const Q: BlockReason = BlockReason::Question;
pub(super) const PLAN: BlockReason = BlockReason::Plan;

pub(super) fn file(status: Option<SessionStatus>) -> SessionFile {
    SessionFile {
        pid: 42,
        session_id: ID.to_owned(),
        cwd: PathBuf::from("/srv/a"),
        name: None,
        name_source: None,
        status,
        started_at_ms: None,
        status_updated_at_ms: None,
    }
}

/// The session's file, idle since `since_ms`.
pub(super) fn idle_since(since_ms: u64) -> SessionFile {
    SessionFile {
        status_updated_at_ms: Some(since_ms),
        ..file(Some(SessionStatus::Idle))
    }
}

/// `"<ts> <event> key=value ..."`. Keys: `t` tool, `i` tool use id, `d` detail, `a` agent,
/// `n` note, `e` error (`~` for a space), `s` source, `bg` background tasks. Tool `Ask` stands for
/// `AskUserQuestion` and `Plan` for `ExitPlanMode`, so that each table row fits on a line.
fn ev(spec: &str, seq: usize) -> EventLine {
    let mut words = spec.split_whitespace();
    let mut e = EventLine {
        ts_ms: words.next().unwrap().parse().unwrap(),
        seq: seq as u64,
        event: words.next().unwrap().into(),
        session_id: ID.to_owned(),
        ..EventLine::default()
    };
    for kv in words {
        let (k, raw) = kv.split_once('=').unwrap();
        let v = Some(raw.to_owned());
        match k {
            "t" => {
                let tool = match raw {
                    "Ask" => "AskUserQuestion",
                    "Plan" => "ExitPlanMode",
                    _ => raw,
                };
                e.tool = Some(tool.to_owned());
            }
            "i" => e.tool_use_id = v,
            "d" => e.detail = v,
            "a" => e.agent_id = v,
            "n" => e.note = v,
            "e" => e.error = Some(raw.replace('~', " ")),
            "s" => e.source = v,
            "bg" => e.background_tasks = raw.parse().unwrap(),
            _ => panic!("unknown key {k}"),
        }
    }
    e
}

fn run(busy: bool, events: &[&str]) -> (Tracker, Vec<Transition>) {
    run_polls(busy, &[events])
}

/// Feeds each batch to its own `step`, as successive polls do; returns the last step's
/// transitions.
pub(super) fn run_polls(busy: bool, polls: &[&[&str]]) -> (Tracker, Vec<Transition>) {
    let f = file(Some(if busy {
        SessionStatus::Busy
    } else {
        SessionStatus::Idle
    }));
    let mut t = Tracker::new(&f, 0);
    let mut out = Vec::new();
    for events in polls {
        let evs: Vec<EventLine> = events.iter().enumerate().map(|(i, s)| ev(s, i)).collect();
        let step = Step {
            // Under a minute after the rate limits these tables hold at 300, so the fallback's
            // wait for a silent transcript never ends here; these tests are of the hook rules.
            now_ms: 60_000,
            file: &f,
            events: &evs,
            transcript: None,
        };
        out = t.step(&step);
    }
    (t, out)
}

pub(super) fn perm(tool: &str) -> BlockReason {
    BlockReason::Permission {
        tool: tool.to_owned(),
    }
}

pub(super) fn blocked(reason: BlockReason, since_ms: u64) -> Activity {
    Activity::Blocked { reason, since_ms }
}

pub(super) fn blk(reason: BlockReason, since_ms: u64) -> Transition {
    Transition::Blocked {
        id: ID.to_owned(),
        reason,
        since_ms,
    }
}

pub(super) fn error(message: &str, since_ms: u64) -> Activity {
    Activity::Error {
        message: message.to_owned(),
        since_ms,
    }
}

pub(super) fn errored(message: &str, since_ms: u64) -> Transition {
    Transition::Errored {
        id: ID.to_owned(),
        message: message.to_owned(),
        since_ms,
    }
}

pub(super) const ASK: &str = "100 PreToolUse t=Ask i=q1 d=which";
const ASK_LATER: &str = "110 PreToolUse t=Ask i=q1 d=which";
pub(super) const BASH: &str = "100 PermissionRequest t=Bash d=ls";
pub(super) const SUB_BASH: &str = "100 PermissionRequest t=Bash d=ls a=a1";
pub(super) const W: Activity = Activity::Working;

/// The activity after the events, and the transitions they made.
pub(super) type Want = (Activity, Vec<Transition>);

/// Blocked for `reason` since `since_ms`, announced once.
pub(super) fn held(reason: BlockReason, since_ms: u64) -> Want {
    (
        blocked(reason.clone(), since_ms),
        vec![blk(reason, since_ms)],
    )
}

/// The `BASH` block, still standing.
pub(super) fn bash_held() -> Want {
    held(perm("Bash"), 100)
}

/// The `BASH` block, announced and then left for `next`.
fn bash_left(next: Activity) -> Want {
    (next, vec![blk(perm("Bash"), 100)])
}

pub(super) fn quiet(activity: Activity) -> Want {
    (activity, vec![])
}

pub(super) fn done(since_ms: u64) -> Activity {
    Activity::Done { since_ms }
}

fn anchored(since_ms: u64) -> Activity {
    Activity::Anchored { since_ms }
}

pub(super) fn check(name: &str, busy: bool, events: &[&str], (want, trans): Want) {
    let (t, out) = run(busy, events);
    assert_eq!(t.activity(), &want, "{name}");
    assert_eq!(out, trans, "{name}");
}

/// Checks each row `name: BUSY|IDLE [events] => want;` on a fresh tracker. A macro rather
/// than a slice of tuples so that every case stays on one line.
macro_rules! table {
    ($($name:literal: $busy:ident [$($e:expr),*] => $want:expr;)*) => {
        $(check($name, $busy, &[$($e),*], $want);)*
    };
}

#[test]
fn prompts_block() {
    table! {
        "question via PreToolUse alone": IDLE [ASK] => held(Q, 100);
        "plan via PreToolUse": IDLE ["7 PreToolUse t=Plan"] => held(PLAN, 7);
        "PreToolUse of another tool": IDLE ["7 PreToolUse t=Bash"] => quiet(anchored(0));
        "permission for Bash": BUSY [BASH] => bash_held();
        "permission names the question": BUSY ["9 PermissionRequest t=Ask"] => held(Q, 9);
        "permission names the plan": BUSY ["9 PermissionRequest t=Plan"] => held(PLAN, 9);
        "permission without a tool": BUSY ["9 PermissionRequest"] => held(perm("permission"), 9);
        "PermissionRequest after PreToolUse": BUSY [ASK, "105 PermissionRequest t=Ask d=which"]
            => held(Q, 100);
        "the same question answered once": BUSY
            [ASK, "105 PermissionRequest t=Ask d=which", "120 PostToolUse t=Ask i=q1"]
            => (W, vec![blk(Q, 100)]);
        "Notification after PermissionRequest": BUSY [BASH, "6100 Notification n=permission_prompt"]
            => bash_held();
        "Notification alone": BUSY ["50 Notification n=permission_prompt"]
            => held(perm("permission"), 50);
        "the same agent's second prompt adds no notice": BUSY [BASH, ASK_LATER]
            => bash_held();
        "a second agent's prompt adds no notice": BUSY
            [SUB_BASH, "105 PermissionRequest t=Edit a=a2"] => bash_held();
        "a notice while a subagent waits": BUSY
            [SUB_BASH, "6100 Notification n=permission_prompt"] => bash_held();
        "ids fill only from the same agent": BUSY ["100 PermissionRequest t=Ask d=x a=a1",
            "105 PreToolUse t=Ask i=Y a=a2", "110 PostToolUse t=Ask i=Y a=a2",
            "120 PostToolUse t=Ask i=Y d=z a=a1"] => held(Q, 100);
        "block, clear, block again": BUSY
            [BASH, "150 PostToolUse t=Bash d=ls", "200 PermissionRequest t=Read"]
            => (blocked(perm("Read"), 200), vec![blk(perm("Bash"), 100), blk(perm("Read"), 200)]);
    }
}

#[test]
fn only_evidence_clears_a_block() {
    table! {
        "sibling with another id": BUSY [ASK, "110 PostToolUse t=Ask i=q2 d=which"] => held(Q, 100);
        "result without an id, same detail": BUSY [ASK, "110 PostToolUse t=Ask d=which"]
            => (W, vec![blk(Q, 100)]);
        "result without an id, other detail": BUSY [ASK, "110 PostToolUse t=Ask d=what"]
            => held(Q, 100);
        "sibling with another detail": BUSY [BASH, "110 PostToolUse t=Bash d=pwd"] => bash_held();
        "sibling with another tool": BUSY [BASH, "110 PostToolUse t=Read d=ls"] => bash_held();
        "matching id": BUSY [ASK, "200 PostToolUse t=Ask i=q1"] => (W, vec![blk(Q, 100)]);
        "matching tool and detail": BUSY [BASH, "150 PostToolUseFailure t=Bash d=ls"]
            => bash_left(W);
        "result stamped before since": BUSY [BASH, "99 PostToolUse t=Bash d=ls"] => bash_held();
        "result stamped at since": BUSY [BASH, "100 PostToolUse t=Bash d=ls"] => bash_left(W);
        "subagent block, main result": BUSY [SUB_BASH, "150 PostToolUse t=Bash d=ls"]
            => bash_held();
        "subagent block, own result": BUSY [SUB_BASH, "150 PostToolUse t=Bash d=ls a=a1"]
            => bash_left(W);
        "UserPromptSubmit": BUSY [BASH, "120 UserPromptSubmit"] => bash_left(W);
        "UserPromptSubmit at since": BUSY [BASH, "100 UserPromptSubmit"] => bash_left(W);
        "stale UserPromptSubmit": BUSY [BASH, "90 UserPromptSubmit"] => bash_held();
        "idle_prompt": BUSY [BASH, "400 Notification n=idle_prompt"] => bash_held();
        "SubagentStart": BUSY [SUB_BASH, "150 SubagentStart a=a2"] => bash_held();
        "PreCompact": BUSY [BASH, "150 PreCompact"] => bash_held();
        "SessionStart compact": BUSY [BASH, "150 SessionStart s=compact"] => bash_held();
        "SessionStart clear": BUSY [BASH, "200 SessionStart s=clear"] => bash_left(anchored(200));
        "the later prompt answered first": BUSY [BASH, ASK_LATER, "120 PostToolUse t=Ask i=q1"]
            => bash_held();
        "both prompts answered": BUSY
            [BASH, ASK_LATER, "120 PostToolUse t=Ask i=q1", "130 PostToolUse t=Bash d=ls"]
            => bash_left(W);
        "a missing id is filled": BUSY ["100 PermissionRequest t=Ask d=x",
            "101 PreToolUse t=Ask i=q1 d=x", "120 PostToolUse t=Ask i=q1 d=y"]
            => (W, vec![blk(Q, 100)]);
        "a question without an id, by tool and detail": BUSY
            ["100 PreToolUse t=Ask d=q", "150 PostToolUse t=Ask d=q"] => (W, vec![blk(Q, 100)]);
        "SubagentStop of the waiting agent": BUSY [SUB_BASH, "300 SubagentStop a=a1"]
            => bash_left(W);
        "stale SubagentStop": BUSY [SUB_BASH, "90 SubagentStop a=a1"] => bash_held();
        "SubagentStop of another agent": BUSY [SUB_BASH, "300 SubagentStop a=a2"] => bash_held();
        "notice block, any result of its agent": BUSY
            ["50 Notification n=permission_prompt", "60 PostToolUse t=Bash"]
            => (W, vec![blk(perm("permission"), 50)]);
        "notice block, stale result": BUSY
            ["50 Notification n=permission_prompt", "40 PostToolUse t=Bash"]
            => held(perm("permission"), 50);
        "notice block, a subagent's result": BUSY
            ["50 Notification n=permission_prompt", "60 PostToolUse t=Bash a=a1"]
            => held(perm("permission"), 50);
        "notice block, UserPromptSubmit": BUSY
            ["50 Notification n=permission_prompt", "60 UserPromptSubmit"]
            => (W, vec![blk(perm("permission"), 50)]);
        "notice block, Stop": BUSY ["50 Notification n=permission_prompt", "60 Stop"]
            => (done(60), vec![blk(perm("permission"), 50)]);
        "UserPromptSubmit keeps a subagent block": BUSY [SUB_BASH, "120 UserPromptSubmit"]
            => bash_held();
        "a known id is kept": BUSY [ASK, "101 PreToolUse t=Ask i=q2", "120 PostToolUse t=Ask i=q2"]
            => held(Q, 100);
    }
}

#[test]
fn turns_end_done_or_errored() {
    table! {
        "Stop with background tasks": BUSY ["300 Stop bg=1"] => quiet(agents_out(300, 1));
        "Stop without background tasks": BUSY ["300 Stop bg=0"] => quiet(done(300));
        "Stop with background tasks, main block": BUSY [BASH, "300 Stop bg=2"]
            => bash_left(agents_out(300, 2));
        "Stop with background tasks, subagent block": BUSY [SUB_BASH, "300 Stop bg=2"]
            => bash_held();
        "Stop without background tasks, block": BUSY [SUB_BASH, "300 Stop"]
            => bash_left(done(300));
        "StopFailure": BUSY ["300 StopFailure e=server_error"]
            => (error("server_error", 300), vec![errored("server_error", 300)]);
        "StopFailure without text": BUSY ["300 StopFailure"]
            => (error("error", 300), vec![errored("error", 300)]);
        "StopFailure with empty text": BUSY ["300 StopFailure e="]
            => (error("error", 300), vec![errored("error", 300)]);
        "StopFailure with blank text": BUSY ["300 StopFailure e=~~"]
            => (error("error", 300), vec![errored("error", 300)]);
        "StopFailure keeps spaces in text": BUSY ["300 StopFailure e=~x~"]
            => (error(" x ", 300), vec![errored(" x ", 300)]);
        "StopFailure rate limit is held": BUSY ["300 StopFailure e=rate_limit"] => quiet(W);
        "stale StopFailure": BUSY [BASH, "90 StopFailure e=x"] => bash_held();
        "idle_prompt while working": BUSY ["400 Notification n=idle_prompt"] => quiet(done(400));
        "idle_prompt after a rate limit": BUSY
            ["300 StopFailure e=rate_limit", "360000 Notification n=idle_prompt"] => quiet(W);
        "a repeated failure errs once": BUSY ["300 StopFailure e=x", "310 StopFailure e=x"]
            => (error("x", 310), vec![errored("x", 300)]);
        "idle_prompt while anchored": IDLE ["400 Notification n=idle_prompt"]
            => quiet(anchored(0));
        "a result after an error": BUSY ["300 StopFailure e=x", "400 PostToolUse t=Bash"]
            => (W, vec![errored("x", 300)]);
        "a result after done": IDLE ["300 Stop", "400 PostToolUse t=Bash"] => quiet(W);
    }
}

#[test]
fn other_events_work_or_rest() {
    table! {
        "other notification": BUSY ["400 Notification n=auth_success"] => quiet(W);
        "SubagentStart": IDLE ["5 SubagentStart a=a1"] => quiet(W);
        "SubagentStop": IDLE ["5 SubagentStop a=a1"] => quiet(anchored(0));
        "PreCompact": IDLE ["5 PreCompact"] => quiet(W);
        "SessionStart compact": IDLE ["5 SessionStart s=compact"] => quiet(W);
        "SessionStart startup": BUSY ["500 SessionStart s=startup"] => quiet(anchored(500));
        "SessionEnd": BUSY ["500 SessionEnd"] => quiet(W);
        "UserPromptSubmit": IDLE ["500 UserPromptSubmit"] => quiet(W);
        "unknown event": IDLE ["500 Elsewhere"] => quiet(anchored(0));
    }
}

#[test]
fn new_follows_the_file_status() {
    let busy = Tracker::new(&file(Some(SessionStatus::Busy)), 7);
    assert_eq!(busy.activity(), &Activity::Working);
    for status in [Some(SessionStatus::Idle), Some(SessionStatus::Other), None] {
        let t = Tracker::new(&file(status), 7);
        assert_eq!(t.activity(), &Activity::Anchored { since_ms: 7 });
    }
    assert!(!busy.saw_hooks());
    assert_eq!(busy.plan_limit(), None);
    assert_eq!(busy.subagents(), 0);
}

#[test]
fn doing_describes_the_wait_or_the_work() {
    let doing = |events: &[&str]| run(BUSY, events).0.doing().unwrap_or("none").to_owned();
    assert_eq!(doing(&[BASH]), "Bash: ls");
    assert_eq!(doing(&["1 PermissionRequest t=Bash"]), "Bash");
    assert_eq!(doing(&[ASK]), "which");
    assert_eq!(doing(&["1 PreToolUse t=Plan"]), "none");
    assert_eq!(doing(&["1 PostToolUse t=Read d=a.rs"]), "Read a.rs");
    assert_eq!(doing(&["1 PostToolUse t=Read"]), "Read");
    assert_eq!(doing(&["1 PostToolUse t=Read", "2 PostToolUse"]), "none");
    assert_eq!(doing(&[BASH, "150 PostToolUse"]), "Bash: ls");
    assert_eq!(doing(&[BASH, "150 Stop bg=1"]), "none");
    assert_eq!(
        doing(&["1 PostToolUse t=Read", "2 SubagentStart a=a"]),
        "Read"
    );
    assert_eq!(doing(&["1 PostToolUse t=Read", "2 Stop"]), "none");
    assert_eq!(
        doing(&["1 PostToolUse t=Read", "2 UserPromptSubmit"]),
        "none"
    );
    assert_eq!(doing(&[BASH, ASK_LATER]), "Bash: ls");
    assert_eq!(
        doing(&[BASH, ASK_LATER, "200 PostToolUse t=Bash d=ls"]),
        "which"
    );
    assert_eq!(doing(&[A1, A2_EDIT, A2_EDIT_DONE]), "Bash: npm");
}

#[test]
fn turn_start_lasts_until_the_turn_ends() {
    const PROMPT: &str = "120 UserPromptSubmit";
    let turn = |events: &[&str]| run(BUSY, events).0.turn_started_ms();
    assert_eq!(turn(&[PROMPT]), Some(120));
    assert_eq!(turn(&[PROMPT, "130 PermissionRequest t=Bash"]), Some(120));
    assert_eq!(turn(&[PROMPT, "130 PostToolUse t=Bash"]), Some(120));
    assert_eq!(turn(&[PROMPT, "130 Stop"]), None);
    assert_eq!(turn(&[PROMPT, "130 StopFailure e=x"]), None);
    assert_eq!(turn(&[PROMPT, "130 SessionStart s=clear"]), None);
    assert_eq!(turn(&[BASH, "90 UserPromptSubmit"]), None);
}

#[test]
fn subagents_are_counted_until_they_stop() {
    let count = |events: &[&str]| run(BUSY, events).0.subagents();
    let two = ["1 SubagentStart a=a1", "2 SubagentStart a=a2"];
    assert_eq!(count(&two), 2);
    assert_eq!(count(&[two[0], two[1], "3 SubagentStop a=a1"]), 1);
    assert_eq!(count(&[two[0], "2 SubagentStart", "3 SubagentStop"]), 1);
    assert_eq!(count(&[two[0], two[1], "3 Stop bg=1"]), 2);
    assert_eq!(count(&[two[0], two[1], "3 Stop"]), 0);
    assert_eq!(count(&[two[0], "3 SessionStart s=startup"]), 0);
    assert_eq!(count(&[two[0], "3 SessionStart s=compact"]), 1);
    assert_eq!(
        count(&[BASH, "1 SubagentStart a=a1", "50 SessionStart s=resume"]),
        1
    );
    assert_eq!(count(&[BASH, "1 SubagentStart a=a1", "50 Stop"]), 1);
}

#[test]
fn any_event_marks_hooks_seen() {
    assert!(run(IDLE, &["1 SessionEnd"]).0.saw_hooks());
    assert!(!run(IDLE, &[]).0.saw_hooks());
}

#[test]
fn a_rate_limit_waits_until_a_new_prompt() {
    let (t, _) = run(BUSY, &["300 StopFailure e=rate_limit"]);
    assert_eq!(t.pending_rate_limit, Some(300));
    let (t, _) = run(
        BUSY,
        &["300 StopFailure e=rate_limit", "400 UserPromptSubmit"],
    );
    assert_eq!(t.pending_rate_limit, None);
}

#[test]
fn last_event_is_the_newest_seen() {
    assert_eq!(run(IDLE, &[]).0.last_event_ms(), None);
    let (t, _) = run_polls(IDLE, &[&["300 SessionEnd"], &["100 SessionEnd"]]);
    assert_eq!(t.last_event_ms(), Some(300));
}

pub(super) fn check_polls(name: &str, first: &[&str], late: &str, (want, trans): Want) {
    let (t, out) = run_polls(BUSY, &[first, &[late]]);
    assert_eq!(t.activity(), &want, "{name}");
    assert_eq!(out, trans, "{name}");
}

/// Rows `name: [first poll's events] then late_event => want;`: the late line comes in the
/// next poll, and `want` holds that poll's transitions only.
macro_rules! polls {
    ($($name:literal: [$($e:expr),*] then $late:literal => $want:expr;)*) => {
        $(check_polls($name, &[$($e),*], $late, $want);)*
    };
}

#[test]
fn a_prompt_line_landing_after_its_answer_is_ignored() {
    polls! {
        "permission": ["130 PostToolUse t=Read d=x"] then "100 PermissionRequest t=Read d=x"
            => quiet(W);
        "notice": ["7000 PostToolUse t=Bash"] then "6100 Notification n=permission_prompt"
            => quiet(W);
        "after the turn": ["300 Stop"] then "200 PermissionRequest t=Bash" => quiet(done(300));
        "after its agent stopped": ["130 SubagentStop a=a1"]
            then "100 PermissionRequest t=Bash a=a1" => quiet(W);
        // The turn's end forgets subagents, but the main agent's stop still dates its lines.
        "main, after the turn": ["130 PostToolUse a=a1", "200 Stop"]
            then "150 PermissionRequest t=Bash" => quiet(done(200));
    }
}

#[test]
fn a_prompt_line_not_older_than_its_agents_answer_blocks() {
    polls! {
        "same time": ["100 PostToolUse t=Read"] then "100 PermissionRequest t=Bash"
            => held(perm("Bash"), 100);
        "another agent's answer": ["130 PostToolUse t=Read a=a1"]
            then "100 PermissionRequest t=Read" => held(perm("Read"), 100);
        "its answer in the next poll": [BASH] then "150 PostToolUse t=Bash d=ls" => quiet(W);
    }
}

#[test]
fn visit_anchors_done_only() {
    let (mut done, _) = run(BUSY, &["300 Stop"]);
    done.visit(900);
    assert_eq!(done.activity(), &Activity::Anchored { since_ms: 900 });
    let (mut working, _) = run(BUSY, &[]);
    working.visit(900);
    assert_eq!(working.activity(), &Activity::Working);
    let (mut waiting, _) = run(BUSY, &[BASH]);
    waiting.visit(900);
    assert_eq!(waiting.activity(), &blocked(perm("Bash"), 100));
}

#[test]
fn settle_replayed_anchors_done_before_the_cutoff() {
    let settle = |cutoff: u64| {
        let (mut t, _) = run(BUSY, &["300 Stop"]);
        t.settle_replayed(cutoff);
        t.activity().clone()
    };
    assert_eq!(settle(301), Activity::Anchored { since_ms: 300 });
    assert_eq!(settle(300), Activity::Done { since_ms: 300 });
    assert_eq!(settle(299), Activity::Done { since_ms: 300 });
    let (mut working, _) = run(BUSY, &[]);
    working.settle_replayed(u64::MAX);
    assert_eq!(working.activity(), &Activity::Working);
}
