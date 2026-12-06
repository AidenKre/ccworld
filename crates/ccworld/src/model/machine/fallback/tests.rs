mod once;
mod waiting;

use std::path::PathBuf;

use super::{IDLE_FALLBACK_MS, RATE_LIMIT_SILENCE_MS};
use crate::claude::sessions::{SessionFile, SessionStatus};
use crate::claude::transcript::{ApiError, QuotaHit, TranscriptFacts};
use crate::events::EventLine;
use crate::model::machine::{Step, Tracker};
use crate::model::types::{Activity, BlockReason, PlanLimit, Transition};

const ID: &str = "s1";
/// Every quota in the table resets at this time in seconds, so at 100 000 ms.
const RESET_S: u64 = 100;

fn num(s: &str) -> u64 {
    s.parse().unwrap()
}

fn status(s: &str) -> Option<SessionStatus> {
    match s {
        "busy" => Some(SessionStatus::Busy),
        "idle" => Some(SessionStatus::Idle),
        "waiting" => Some(SessionStatus::Waiting),
        "-" => None,
        _ => panic!("unknown status {s}"),
    }
}

fn file(status: Option<SessionStatus>, updated: Option<u64>) -> SessionFile {
    SessionFile {
        pid: 42,
        session_id: ID.to_owned(),
        cwd: PathBuf::from("/srv/a"),
        name: None,
        name_source: None,
        status,
        started_at_ms: None,
        status_updated_at_ms: updated,
    }
}

/// `"<ts> <event> key=value ..."` with keys `t` tool, `i` tool use id, `a` agent, `e` error.
fn ev(spec: &str, seq: usize) -> EventLine {
    let mut words = spec.split_whitespace();
    let mut e = EventLine {
        ts_ms: num(words.next().unwrap()),
        seq: seq as u64,
        event: words.next().unwrap().to_owned(),
        session_id: ID.to_owned(),
        ..EventLine::default()
    };
    for kv in words {
        let (k, v) = kv.split_once('=').unwrap();
        let v = Some(v.to_owned());
        match k {
            "t" => e.tool = v,
            "i" => e.tool_use_id = v,
            "a" => e.agent_id = v,
            "e" => e.error = v,
            _ => panic!("unknown key {k}"),
        }
    }
    e
}

/// `"unblock=<ms> end=<ms> line=<ms> reply=<ms> err=<ts>:<kind> quota=<ts>"`, any subset. A
/// quota is a `rate_limit` error at `ts` that resets at `RESET_S`.
fn facts(spec: &str) -> TranscriptFacts {
    let mut f = TranscriptFacts::default();
    for kv in spec.split_whitespace() {
        let (k, v) = kv.split_once('=').unwrap();
        match k {
            "unblock" => f.last_unblock_ms = Some(num(v)),
            "end" => f.last_turn_end_ms = Some(num(v)),
            "line" => f.last_line_ms = Some(num(v)),
            "reply" => f.output = vec![(num(v), 10)],
            "err" => {
                let (ts, kind) = v.split_once(':').unwrap();
                let (ts_ms, kind) = (num(ts), kind.to_owned());
                f.api_error = Some(ApiError {
                    ts_ms,
                    kind,
                    quota: None,
                });
            }
            "quota" => {
                f.api_error = Some(ApiError {
                    ts_ms: num(v),
                    kind: "rate_limit".to_owned(),
                    quota: Some(QuotaHit {
                        window: "five_hour".to_owned(),
                        resets_at_s: RESET_S,
                    }),
                });
            }
            _ => panic!("unknown key {k}"),
        }
    }
    f
}

/// One poll: `"<now> <status> <updated|-> [| event, event] [| facts]"`. An empty event part
/// is no events; a missing facts part is an unchanged transcript. `"visit <now>"` is the
/// person looking at the session instead.
fn step(t: &mut Tracker, spec: &str) -> Vec<Transition> {
    if let Some(now) = spec.strip_prefix("visit ") {
        t.visit(num(now));
        return Vec::new();
    }
    let mut parts = spec.split('|').map(str::trim);
    let head: Vec<&str> = parts.next().unwrap().split_whitespace().collect();
    let updated = (head[2] != "-").then(|| num(head[2]));
    let f = file(status(head[1]), updated);
    let events: Vec<EventLine> = (parts.next().unwrap_or("").split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .enumerate()
        .map(|(i, s)| ev(s, i))
        .collect();
    let facts = parts.next().map(facts);
    t.step(&Step {
        now_ms: num(head[0]),
        file: &f,
        events: &events,
        transcript: facts.as_ref(),
    })
}

/// A tracker that started with `start` at 0, then every poll; all transitions in order.
fn run(start: &str, polls: &[&str]) -> (Tracker, Vec<Transition>) {
    let mut t = Tracker::new(&file(status(start), None), 0);
    let out = polls.iter().flat_map(|p| step(&mut t, p)).collect();
    (t, out)
}

fn reason(s: &str) -> BlockReason {
    match s {
        "question" => BlockReason::Question,
        "waiting" => BlockReason::Waiting,
        tool => BlockReason::Permission {
            tool: tool.to_owned(),
        },
    }
}

/// `working`, `blocked:<tool|question>:<ms>`, `done:<ms>`, `anchored:<ms>`, `limited:<ms>`
/// (resetting at `RESET_S`), `error:<kind>:<ms>`.
fn activity(spec: &str) -> Activity {
    if spec == "working" {
        return Activity::Working;
    }
    let w: Vec<&str> = spec.split(':').collect();
    let since_ms = num(w.last().unwrap());
    match w[0] {
        "blocked" => Activity::Blocked {
            reason: reason(w[1]),
            since_ms,
        },
        "done" => Activity::Done { since_ms },
        "anchored" => Activity::Anchored { since_ms },
        "limited" => Activity::Limited {
            resets_at_s: RESET_S,
            since_ms,
        },
        "error" => Activity::Error {
            message: w[1].to_owned(),
            since_ms,
        },
        _ => panic!("unknown activity {spec}"),
    }
}

fn limit() -> PlanLimit {
    PlanLimit {
        window: "five_hour".to_owned(),
        resets_at_s: RESET_S,
    }
}

/// Space-separated `blocked:<tool|question>:<ms>`, `errored:<kind>:<ms>`, `limit:<ms>`.
fn transitions(spec: &str) -> Vec<Transition> {
    let one = |s: &str| {
        let w: Vec<&str> = s.split(':').collect();
        let (id, since_ms) = (ID.to_owned(), num(w.last().unwrap()));
        match w[0] {
            "blocked" => Transition::Blocked {
                id,
                reason: reason(w[1]),
                since_ms,
            },
            "errored" => Transition::Errored {
                id,
                message: w[1].to_owned(),
                since_ms,
            },
            "limit" => Transition::PlanLimitHit {
                limit: limit(),
                since_ms,
            },
            _ => panic!("unknown transition {s}"),
        }
    };
    spec.split_whitespace().map(one).collect()
}

/// Each case is a line `<start status>: <name>`, then indented lines: one per poll (see
/// `step`), then `=> <activity> | <transitions> | <limit|->` for the state after the last
/// poll, every transition of all polls and whether a plan limit is still active.
const CASES: &str = "
busy: a denial clears a main-agent block
  1000 busy - | 1000 PermissionRequest t=Bash i=u1
  3000 busy - | | unblock=2000
  => working | blocked:Bash:1000 | -
busy: a denial leaves a subagent's block
  1000 busy - | 1000 PermissionRequest t=Bash i=u1 a=x
  3000 busy - | | unblock=2000
  => blocked:Bash:1000 | blocked:Bash:1000 | -
busy: an unblock at the block's own time does not clear it
  1000 busy - | 1000 PermissionRequest t=Bash i=u1
  3000 busy - | | unblock=1000
  => blocked:Bash:1000 | blocked:Bash:1000 | -
busy: an unblock between two prompts clears only the older
  3000 busy - | 1000 PermissionRequest t=Bash i=u1, 3000 PreToolUse t=AskUserQuestion i=u2
  4000 busy - | | unblock=2000
  => blocked:question:3000 | blocked:Bash:1000 | -
busy: a prompt line older than an unblock lands late and is refused
  3000 busy - | | unblock=2000
  4000 busy - | 1500 PermissionRequest t=Bash i=u9
  => working | | -
busy: a prompt line newer than an unblock opens
  3000 busy - | | unblock=2000
  4000 busy - | 2500 PermissionRequest t=Bash i=u9
  => blocked:Bash:2500 | blocked:Bash:2500 | -
busy: an unblock at 0 is no unblock
  1000 busy - | | unblock=0
  => working | | -
busy: an unblock with no open prompt leaves Done alone
  1000 busy - | 1000 Stop
  2000 busy - | | unblock=1500
  => done:1000 | | -
busy: a quota hit is Limited with one PlanLimitHit and no Errored
  2000 idle 1600 | | quota=1500
  => limited:1500 | limit:1500 | limit
busy: the same reset time again reports nothing new
  2000 idle 1600 | | quota=1500
  3000 idle 1600 | | quota=2500
  => limited:2500 | limit:1500 | limit
busy: Limited holds a millisecond before the reset
  2000 idle 1600 | | quota=1500
  99999 idle 1600
  => limited:1500 | limit:1500 | limit
busy: Limited anchors at the reset
  2000 idle 1600 | | quota=1500
  100000 idle 1600
  => anchored:100000 | limit:1500 | -
busy: a quota that has already lifted is ignored
  100000 busy - | | quota=1500
  => working | | -
busy: a pending rate limit gives way to a quota hit
  1000 busy - | 1000 StopFailure e=rate_limit
  2000 busy - | | quota=1000
  61000 busy -
  => limited:1000 | limit:1000 | limit
busy: a quota hit seen first is not undone by a late StopFailure
  2000 busy - | | quota=1000
  3000 busy - | 1000 StopFailure e=rate_limit
  61000 busy -
  => limited:1000 | limit:1000 | limit
busy: a plain rate limit errs after a silent minute
  2000 busy - | | err=1000:rate_limit line=1000
  61000 busy -
  => error:rate_limit:1000 | errored:rate_limit:1000 | -
busy: a plain rate limit waits a millisecond short of the minute
  2000 busy - | | err=1000:rate_limit line=1000
  60999 busy -
  => working | | -
busy: a newer reply cancels a plain rate limit
  2000 busy - | | err=1000:rate_limit line=1000
  30000 busy - | | err=1000:rate_limit line=20000 reply=20000
  100000 busy -
  => working | | -
busy: a newer real prompt cancels a plain rate limit
  2000 busy - | | err=1000:rate_limit line=1000
  30000 busy - | | line=20000 unblock=20000
  100000 busy -
  => working | | -
busy: system lines, a reply and a prompt at the error keep a rate limit pending
  2000 busy - | | err=1000:rate_limit line=1000
  3000 busy - | | end=1008 line=20000 reply=1000 unblock=1000
  61000 busy -
  => error:rate_limit:1000 | errored:rate_limit:1000 | -
busy: a rate limit from StopFailure errs after a silent minute
  1000 busy - | 1000 StopFailure e=rate_limit
  61000 busy -
  => error:rate_limit:1000 | errored:rate_limit:1000 | -
busy: server_error errs at once
  2000 busy - | | err=1000:server_error line=1000
  => error:server_error:1000 | errored:server_error:1000 | -
busy: an error without a last line errs
  2000 busy - | | err=1000:server_error
  => error:server_error:1000 | errored:server_error:1000 | -
busy: an error before a real prompt is old
  3000 busy - | | err=1000:server_error unblock=2000
  => working | | -
busy: an error at a real prompt's own time counts
  3000 busy - | | err=1000:server_error unblock=1000
  => error:server_error:1000 | errored:server_error:1000 | -
busy: as written, a quota hit without hooks is Limited
  5100 idle 5008 | | quota=5000 end=5008 line=5008
  => limited:5000 | limit:5000 | limit
busy: as written, a quota hit with hooks is Limited
  5000 busy - | 5000 StopFailure e=rate_limit
  5100 idle 5008 | | quota=5000 end=5008 line=5008
  20000 idle 5008
  => limited:5000 | limit:5000 | limit
busy: as written, a server error errs
  5100 idle 5008 | | err=5000:server_error end=5008 line=5008
  => error:server_error:5000 | errored:server_error:5000 | -
busy: as written, a plain rate limit with hooks waits out its minute
  5000 busy - | 5000 StopFailure e=rate_limit
  5100 idle 5008 | | err=5000:rate_limit end=5008 line=5008
  64999 idle 5008
  => working | | -
busy: as written, a plain rate limit with hooks errs after its minute
  5000 busy - | 5000 StopFailure e=rate_limit
  5100 idle 5008 | | err=5000:rate_limit end=5008 line=5008
  65000 idle 5008
  => error:rate_limit:5000 | errored:rate_limit:5000 | -
busy: as written, a plain rate limit without hooks holds the turn for its minute
  5100 idle 5008 | | err=5000:rate_limit end=5008 line=5008
  64999 idle 5008
  => working | | -
busy: as written, a plain rate limit without hooks errs after its minute
  5100 idle 5008 | | err=5000:rate_limit end=5008 line=5008
  65000 idle 5008
  => error:rate_limit:5000 | errored:rate_limit:5000 | -
busy: an error older than the running turn is old
  5000 busy - | 5000 UserPromptSubmit | err=1000:server_error line=1000
  => working | | -
busy: an error at the running turn's start counts
  5000 busy - | 1000 UserPromptSubmit | err=1000:server_error line=1000
  => error:server_error:1000 | errored:server_error:1000 | -
busy: no hooks, busy to idle is Done at the change
  5000 idle 4000
  => done:4000 | | -
busy: no hooks, busy to idle without a time is Done now
  5000 idle -
  => done:5000 | | -
busy: no hooks, a turn end after the turn began is Done
  2000 busy 1000 | | end=1500
  => done:1500 | | -
busy: no hooks, a turn end at the turn's start is the last turn
  2000 busy 1000 | | end=1000
  => working | | -
idle: no hooks, idle at start is Anchored
  1000 idle 500
  => anchored:0 | | -
idle: no hooks, a new busy status is Working and its idle Done
  2000 busy 1500
  4000 idle 3000
  => done:3000 | | -
idle: no hooks, the old turn's end does not end the new turn
  2000 busy 1500 | | end=1400
  => working | | -
busy: no hooks, a busy status older than the turn end stays Done
  2000 busy 1000 | | end=1500
  3000 busy 1000
  => done:1500 | | -
busy: no hooks, a busy status at the state's own time stays Done
  2000 idle 1000
  3000 busy 1000
  => done:1000 | | -
idle: no hooks, a visit before the busy status is read does not hide the turn
  2000 busy 1500
  3000 idle 2500
  visit 3800
  4000 busy 3500
  16000 busy 3500 | | end=15000
  => done:15000 | | -
busy: no hooks, a busy status already read stays put after a visit
  2000 busy 1000 | | end=1500
  visit 3000
  4000 busy 1000
  => anchored:3000 | | -
busy: no hooks, a resume read a poll after the limit lifted is Working
  2000 idle 1600 | | quota=1500
  100000 idle 1600
  101000 busy 100000
  => working | limit:1500 | -
busy: no hooks, a busy status at an error's own time stays Error
  1500 idle 1000 | | err=1200:server_error line=1200
  3000 busy 1200
  => error:server_error:1200 | errored:server_error:1200 | -
busy: no hooks, a busy status without a time stays Done
  2000 idle 1000
  3000 busy -
  => done:1000 | | -
busy: no hooks, a newer busy status leaves an error
  1500 idle 1000 | | err=1200:server_error line=1200
  3000 busy 2000
  => working | errored:server_error:1200 | -
busy: idle fallback waits a millisecond short
  1000 busy - | 1000 UserPromptSubmit
  6999 idle 2000
  => working | | -
busy: idle fallback anchors after the wait
  1000 busy - | 1000 UserPromptSubmit
  7000 idle 2000
  => anchored:7000 | | -
busy: an event at the status change still lets it anchor
  2000 busy - | 2000 UserPromptSubmit
  10000 idle 2000
  => anchored:10000 | | -
busy: an event newer than the status change keeps it Working
  2500 busy - | 1000 UserPromptSubmit, 2500 PostToolUse t=Read
  10000 idle 2000
  => working | | -
busy: idle fallback needs the change time
  1000 busy - | 1000 UserPromptSubmit
  10000 idle -
  => working | | -
busy: idle fallback needs an idle status
  1000 busy - | 1000 UserPromptSubmit
  10000 busy 2000
  => working | | -
busy: idle fallback leaves Done alone
  1000 busy - | 1000 Stop
  10000 idle 1000
  => done:1000 | | -
busy: idle fallback waits out a pending rate limit
  1000 busy - | 1000 StopFailure e=rate_limit
  8000 idle 1000
  => working | | -
busy: no hooks, a waiting status is Blocked of unknown kind
  2000 waiting 1500
  => blocked:waiting:1500 | blocked:waiting:1500 | -
busy: no hooks, busy after waiting is Working
  2000 waiting 1500
  3000 busy 2500
  => working | blocked:waiting:1500 | -
busy: with hooks, a waiting status does not block
  1000 busy - | 1000 UserPromptSubmit
  3000 waiting 2000
  => working | | -
busy: with hooks, busy to idle is not Done
  1000 busy - | 1000 UserPromptSubmit
  3000 idle 2000
  => working | | -
busy: with hooks, a turn end is not Done
  3000 busy 1000 | 1000 UserPromptSubmit | end=2000
  => working | | -
busy: a hookless turn stays working while the file says waiting
  1000 busy 1000
  2000 waiting 2000
  => working | | -
busy: a hookless turn ends Done at the idle that follows a waiting spell
  1000 busy 1000
  2000 waiting 2000
  3000 busy 3000
  4000 idle 4000
  => done:4000 | | -
busy: a real approval order, pre-tool then permission request, blocks as a question
  1000 busy 1000 | 900 PreToolUse t=AskUserQuestion i=u1, 1000 PermissionRequest t=AskUserQuestion
  2000 waiting 2000
  => blocked:question:900 | blocked:question:900 | -
";

#[test]
fn table() {
    let mut cases: Vec<Vec<&str>> = Vec::new();
    for line in CASES.trim().lines() {
        match line.strip_prefix("  ") {
            Some(body) => cases.last_mut().unwrap().push(body),
            None => cases.push(vec![line]),
        }
    }
    assert!(cases.len() >= 20);
    for lines in cases {
        let (start, name) = lines[0].split_once(": ").unwrap();
        let want = lines.last().unwrap().strip_prefix("=> ").unwrap();
        let want: Vec<&str> = want.split('|').map(str::trim).collect();
        let (t, out) = run(start, &lines[1..lines.len() - 1]);
        assert_eq!(t.activity(), &activity(want[0]), "{name}: activity");
        assert_eq!(out, transitions(want[1]), "{name}: transitions");
        let active = (want[2] == "limit").then(limit);
        assert_eq!(t.plan_limit(), active.as_ref(), "{name}: plan limit");
    }
}

#[test]
fn limited_asks_for_no_attention() {
    let (t, _) = run("busy", &["2000 idle 1600 | | quota=1500"]);
    assert!(!t.activity().needs_attention());
}

#[test]
fn a_busy_turn_without_hooks_starts_at_the_status_change() {
    let (t, _) = run("idle", &["2000 busy 1500"]);
    assert_eq!(t.turn_started_ms(), Some(1500));
    let (t, _) = run("busy", &["2000 busy -"]);
    assert_eq!(t.turn_started_ms(), Some(2000));
}

#[test]
fn the_waits_are_a_minute_and_five_seconds() {
    assert_eq!(RATE_LIMIT_SILENCE_MS, 60_000);
    assert_eq!(IDLE_FALLBACK_MS, 5_000);
}
