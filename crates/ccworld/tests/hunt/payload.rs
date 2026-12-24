//! The text and bytes a run writes: session files, hook payloads and transcript lines in
//! Claude Code's field names and key order (`.notes/build/facts-claude.md`), and damaged
//! versions of them. Every value is invented.
//!
//! Must not know: where the files go or what the app makes of them.

use std::cell::RefCell;

use ccworld::world::rng::Rng;

use super::steps::{Ev, Line, pick};

mod events;
mod hostile;
mod session;
mod statusline;

pub(crate) use events::{closed, padded_line};
pub(crate) use hostile::{FRESH, SHAPES as HOSTILE_SHAPES, hostile};
pub(crate) use session::{
    file as stray_file, limit as session_limit, stray_pid, stray_sid, twin_sid,
};
pub(crate) use statusline::snapshot;

/// When the plan limit in a `Limit` transcript line lifts, in seconds since the epoch: an hour
/// after every run starts (2026-01-02 03:00:00 UTC).
pub(crate) const LIMIT_RESETS_S: u64 = 1_767_326_400;

/// How long after a run starts its plan limit lifts, in milliseconds.
pub(crate) const LIMIT_LASTS_MS: u64 = (LIMIT_RESETS_S - 1_767_322_800) * 1_000;

/// `s` as the inside of a JSON string.
pub(crate) fn esc(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => {
                out.extend(format!("\\u{:04x}", u32::from(c)).chars());
            }
            c => out.push(c),
        }
    }
    out
}

thread_local! {
    /// How many times `/clear` gave the process in each slot a new session id, in this thread's run.
    static CLEARS: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
}

/// Forgets every `/clear` of this thread's run: each slot has its first id again.
pub(crate) fn reset_ids() {
    CLEARS.with(|c| c.borrow_mut().clear());
}

/// `/clear` in `slot`: the process keeps its pid and the session gets a new id.
pub(crate) fn clear_id(slot: u8) {
    CLEARS.with(|c| {
        let mut c = c.borrow_mut();
        let len = c.len().max(usize::from(slot) + 1);
        c.resize(len, 0);
        c[usize::from(slot)] += 1;
    });
}

/// The id of the session in `slot`: the first of the run until `/clear` ([`clear_id`]), then a
/// new one each time.
pub(crate) fn sid(slot: u8) -> String {
    let clears = CLEARS.with(|c| c.borrow().get(usize::from(slot)).copied().unwrap_or(0));
    format!("5e55a0a1-7c3b-4d2e-9f00-{clears:04}000000{slot:02}")
}

/// The process id of the session in `slot`.
pub(crate) fn pid(slot: u8) -> u32 {
    100 + u32::from(slot)
}

/// The directory a session called `name` works in; the app shows its last part as the name.
pub(crate) fn cwd(name: &str) -> String {
    format!("/srv/{name}")
}

/// Where Claude Code keeps the transcript of the session in `slot` called `name`, under the
/// projects directory: the working directory with `/` and `.` turned into `-`.
pub(crate) fn transcript_rel(slot: u8, name: &str) -> String {
    let dir: String = cwd(name)
        .chars()
        .map(|c| if c == '/' || c == '.' { '-' } else { c })
        .collect();
    format!("{dir}/{}.jsonl", sid(slot))
}

/// `ms` since the epoch as the timestamp Claude Code writes, `2026-01-02T03:04:05.006Z`.
pub(crate) fn iso(ms: u64) -> String {
    let (days, rest) = (i64::try_from(ms / 86_400_000).unwrap_or(0), ms % 86_400_000);
    // Days since 1970-01-01 to a calendar date (Hinnant's civil_from_days).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rest / 3_600_000,
        rest / 60_000 % 60,
        rest / 1_000 % 60,
        rest % 1_000
    )
}

/// A session file in Claude Code's key order.
pub(crate) fn session_file(
    slot: u8,
    name: &str,
    status: &str,
    started: u64,
    updated: u64,
) -> String {
    format!(
        r#"{{"pid":{},"sessionId":"{}","cwd":"{}","startedAt":{started},"procStart":"Fri Jan  2 02:59:00 2026","version":"2.1.335","peerProtocol":1,"kind":"interactive","entrypoint":"cli","name":"{}","nameSource":"derived","nameSince":{started},"status":"{status}","updatedAt":{updated},"statusUpdatedAt":{updated}}}"#,
        pid(slot),
        sid(slot),
        esc(&cwd(name)),
        esc(name)
    )
}

/// `bytes` bytes of noise from `seed`: any byte value, so usually not UTF-8.
pub(crate) fn noise(seed: u64, bytes: usize) -> Vec<u8> {
    let mut r = Rng::new(seed);
    (0..bytes)
        .map(|_| u8::try_from(r.below(256)).unwrap_or(0))
        .collect()
}

/// The tool inputs a session waits on, the same in the request and in its answer.
const BASH: &str = r#"{"command":"rm -rf /srv/old","description":"Remove"}"#;
/// Another command: a second, different call.
const BASH_B: &str = r#"{"command":"ls /srv/new","description":"List"}"#;
const ASK: &str = r#"{"questions":[{"question":"Paint it?","header":"Hull","options":[{"label":"Red","description":"warm"}],"multiSelect":false}]}"#;
const PLAN: &str = r#"{"plan":"1. sail","planFilePath":"/srv/plan.md"}"#;

/// The `tool_use_id` of a result: a question's answer names the question, and the result of
/// any other tool names a call of its own, as Claude Code's do, so it never answers an open
/// question (R12, decision 10).
fn result_id(tool: &str, question: &str) -> String {
    match tool {
        "AskUserQuestion" => question.to_string(),
        _ => format!("{question}_call"),
    }
}

/// The models an assistant line may name: three real ones and the one Claude Code writes for
/// its own messages.
pub(crate) const MODELS: [&str; 4] = [
    "claude-opus-x",
    "claude-sonnet-x",
    "claude-haiku-x",
    "<synthetic>",
];

/// A hook payload for `ev`, with the fields every event starts with.
pub(crate) fn hook(
    slot: u8,
    ev: Ev,
    transcript: &str,
    tool: &str,
    name: &str,
    id: &str,
) -> Vec<u8> {
    match ev {
        Ev::Junk(seed) => return junk(seed),
        Ev::Hostile(seed) => return hostile(slot, seed),
        _ => {}
    }
    let event = match ev {
        Ev::Start | Ev::Resume | Ev::Clear | Ev::CompactStart => "SessionStart",
        Ev::Prompt => "UserPromptSubmit",
        Ev::Permission | Ev::PermissionB | Ev::PermissionSub | Ev::Plan => "PermissionRequest",
        Ev::ResolveFail => "PostToolUseFailure",
        Ev::Question => "PreToolUse",
        Ev::Resolve | Ev::ResolveB | Ev::ResolveSub => "PostToolUse",
        Ev::Stop | Ev::StopBg => "Stop",
        Ev::Fail | Ev::FailRate => "StopFailure",
        Ev::IdleNote | Ev::PermNote => "Notification",
        Ev::SubStart => "SubagentStart",
        Ev::SubStop => "SubagentStop",
        Ev::Compact => "PreCompact",
        Ev::End | Ev::Junk(_) | Ev::Hostile(_) => "SessionEnd",
    };
    let agent = if matches!(ev, Ev::PermissionSub | Ev::ResolveSub) {
        r#""agent_id":"a1","#
    } else {
        ""
    };
    let common = format!(
        r#""session_id":"{}","prompt_id":"p-1","transcript_path":"{}","cwd":"{}","permission_mode":"default","effort":{{"level":"high"}},{agent}"hook_event_name":"{event}""#,
        sid(slot),
        esc(transcript),
        esc(&cwd(name))
    );
    let extra = match ev {
        Ev::Start => r#","source":"startup","model":"claude-x""#.to_string(),
        Ev::Resume => r#","source":"resume","model":"claude-x""#.to_string(),
        Ev::Clear => r#","source":"clear","model":"claude-x""#.to_string(),
        Ev::CompactStart => r#","source":"compact","model":"claude-x""#.to_string(),
        Ev::PermissionB => format!(r#","tool_name":"Bash","tool_input":{BASH_B},"permission_suggestions":[]"#),
        Ev::PermNote => r#","notification_type":"permission_prompt","message":"needs permission""#.to_string(),
        Ev::StopBg => r#","stop_hook_active":false,"last_assistant_message":"done","background_tasks":[{"id":"b1","type":"subagent"}]"#.to_string(),
        Ev::FailRate => r#","error":"rate_limit","error_details":"429","last_assistant_message":"slow down""#.to_string(),
        Ev::ResolveB | Ev::ResolveSub | Ev::ResolveFail => {
            let input = if ev == Ev::ResolveB { BASH_B } else { BASH };
            let tool = if ev == Ev::ResolveFail { tool } else { "Bash" };
            let input = match tool {
                "AskUserQuestion" => ASK,
                "ExitPlanMode" => PLAN,
                _ => input,
            };
            let id = result_id(tool, id);
            format!(
                r#","tool_name":"{tool}","tool_input":{input},"tool_response":{{}},"tool_use_id":"{id}","duration_ms":12"#
            )
        }
        Ev::Prompt => r#","prompt":"mend the nets""#.to_string(),
        Ev::Permission | Ev::PermissionSub => format!(r#","tool_name":"Bash","tool_input":{BASH},"permission_suggestions":[]"#),
        Ev::Question => format!(r#","tool_name":"AskUserQuestion","tool_input":{ASK},"tool_use_id":"{id}""#),
        Ev::Plan => format!(r#","tool_name":"ExitPlanMode","tool_input":{PLAN}"#),
        Ev::Resolve => {
            let input = match tool {
                "AskUserQuestion" => ASK,
                "ExitPlanMode" => PLAN,
                _ => BASH,
            };
            let id = result_id(tool, id);
            format!(
                r#","tool_name":"{tool}","tool_input":{input},"tool_response":{{}},"tool_use_id":"{id}","duration_ms":12"#
            )
        }
        Ev::Stop => r#","stop_hook_active":false,"last_assistant_message":"done","background_tasks":[]"#.to_string(),
        Ev::Fail => r#","error":"server_error","error_details":"500","last_assistant_message":"boom""#.to_string(),
        Ev::IdleNote => r#","notification_type":"idle_prompt","message":"waiting""#.to_string(),
        Ev::SubStart => r#","agent_id":"a1","agent_type":"general""#.to_string(),
        Ev::SubStop => r#","agent_id":"a1","agent_type":"general","stop_hook_active":false,"background_tasks":[]"#.to_string(),
        Ev::Compact => r#","trigger":"auto","custom_instructions":"""#.to_string(),
        Ev::End | Ev::Junk(_) | Ev::Hostile(_) => r#","reason":"other""#.to_string(),
    };
    format!("{{{common}{extra}}}").into_bytes()
}

/// Something a hook might be handed that is not a payload.
fn junk(seed: u64) -> Vec<u8> {
    let mut r = Rng::new(seed);
    match r.below(6) {
        0 => Vec::new(),
        1 => b"{".to_vec(),
        2 => b"null".to_vec(),
        3 => br#"{"session_id":"../../x","hook_event_name":"Stop"}"#.to_vec(),
        4 => format!(
            r#"{{"session_id":"{}","hook_event_name":"Stop"}}"#,
            "z".repeat(5_000)
        )
        .into_bytes(),
        _ => noise(seed, 1 + pick(&mut r, 400)),
    }
}

/// The file's text cut short, as a writer killed half way leaves it.
pub(crate) fn torn(text: &str, seed: u64) -> String {
    let cut = pick(&mut Rng::new(seed), text.len().max(1));
    let at = (0..=cut)
        .rev()
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(0);
    text.get(..at).unwrap_or("").to_string()
}

/// The bytes appended for a transcript line, newline included unless the line is torn.
pub(crate) fn transcript(slot: u8, line: Line, stamp: &str, name: &str) -> Vec<u8> {
    let head = format!(
        r#""uuid":"u-1","parentUuid":null,"timestamp":"{stamp}","sessionId":"{}","isSidechain":false,"gitBranch":"main","cwd":"{}","version":"2.1.335""#,
        sid(slot),
        esc(&cwd(name))
    );
    let usage = r#""usage":{"input_tokens":1200,"output_tokens":80,"cache_creation_input_tokens":0,"cache_read_input_tokens":4000}"#;
    let text = match line {
        Line::User => {
            format!(r#"{{"type":"user",{head},"message":{{"role":"user","content":"hello"}}}}"#)
        }
        Line::Tool => format!(
            r#"{{"type":"assistant",{head},"requestId":"req_1","message":{{"id":"msg_1","model":"claude-x","role":"assistant","content":[{{"type":"tool_use","id":"toolu_1","name":"Bash","input":{{"command":"ls"}}}}],"stop_reason":"tool_use",{usage}}}}}"#
        ),
        Line::Error => format!(
            r#"{{"type":"assistant",{head},"message":{{"id":"msg_e","model":"<synthetic>","role":"assistant","content":[{{"type":"text","text":"boom"}}],{usage}}},"error":"server_error","apiErrorStatus":500,"isApiErrorMessage":true}}"#
        ),
        Line::Limit => format!(
            r#"{{"type":"assistant",{head},"message":{{"id":"msg_l","model":"<synthetic>","role":"assistant","content":[{{"type":"text","text":"limit"}}],{usage}}},"error":"rate_limit","apiErrorStatus":429,"quotaLimits":{{"status":"rejected","rateLimitType":"five_hour","resetsAt":{LIMIT_RESETS_S}}},"isApiErrorMessage":true}}"#
        ),
        Line::Compact => format!(
            r#"{{"type":"system",{head},"subtype":"compact_boundary","compactMetadata":{{"trigger":"auto","preTokens":967000,"postTokens":20000}}}}"#
        ),
        Line::Model(n) => {
            let model = MODELS[usize::from(n) % MODELS.len()];
            format!(
                r#"{{"type":"assistant",{head},"requestId":"req_1","message":{{"id":"msg_m","model":"{model}","role":"assistant","content":[{{"type":"text","text":"ok"}}],"stop_reason":"end_turn",{usage}}}}}"#
            )
        }
        Line::TurnEnd => {
            format!(r#"{{"type":"system",{head},"subtype":"turn_duration","durationMs":4200}}"#)
        }
        Line::NoQuota => format!(
            r#"{{"type":"assistant",{head},"message":{{"id":"msg_n","model":"<synthetic>","role":"assistant","content":[{{"type":"text","text":"limit"}}],{usage}}},"error":"rate_limit","apiErrorStatus":429,"isApiErrorMessage":true}}"#
        ),
        Line::Torn(seed) => {
            let whole = transcript(slot, Line::Tool, stamp, name);
            let whole = String::from_utf8_lossy(&whole).trim_end().to_string();
            return torn(&whole, seed).into_bytes();
        }
        Line::Garbage(seed) => {
            let mut bytes = noise(seed, 200);
            bytes.retain(|b| *b != b'\n');
            bytes.push(b'\n');
            return bytes;
        }
        Line::Huge(kb) => {
            let whole = transcript(slot, Line::Tool, stamp, name);
            return whole
                .repeat((usize::try_from(kb).unwrap_or(0) * 1024).div_ceil(whole.len().max(1)));
        }
    };
    format!("{text}\n").into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_read_back_to_the_same_millisecond() {
        for ms in [
            0,
            1_767_322_800_000,
            1_767_322_800_123,
            951_827_999_999,
            4_102_444_799_999,
        ] {
            assert_eq!(
                ccworld::clock::parse_iso_ms(&iso(ms)),
                Some(ms),
                "{}",
                iso(ms)
            );
        }
        assert_eq!(iso(1_767_322_800_006), "2026-01-02T03:00:00.006Z");
    }

    #[test]
    fn escaping_makes_any_name_a_json_string() {
        assert_eq!(esc("a\"b\\c\u{1b}\n"), "a\\\"b\\\\c\\u001b\\u000a");
        assert_eq!(esc("港🚢"), "港🚢");
    }

    #[test]
    fn a_session_file_parses_and_carries_its_name_and_status() {
        let text = session_file(3, "dock\"side\u{7}", "busy", 1_000, 2_000);
        let v = ccworld_json::parse(&text).unwrap();
        assert_eq!(
            v.get("pid").and_then(ccworld_json::Value::as_u64),
            Some(103)
        );
        assert_eq!(
            v.get("name").and_then(ccworld_json::Value::as_str),
            Some("dock\"side\u{7}")
        );
        assert_eq!(
            v.get("status").and_then(ccworld_json::Value::as_str),
            Some("busy")
        );
        assert_eq!(
            v.get("sessionId").and_then(ccworld_json::Value::as_str),
            Some(sid(3).as_str())
        );
    }

    #[test]
    fn every_hook_payload_parses_and_names_its_event() {
        let events = [
            (Ev::Start, "SessionStart"),
            (Ev::Prompt, "UserPromptSubmit"),
            (Ev::Permission, "PermissionRequest"),
            (Ev::Question, "PreToolUse"),
            (Ev::Plan, "PermissionRequest"),
            (Ev::Resolve, "PostToolUse"),
            (Ev::Stop, "Stop"),
            (Ev::Fail, "StopFailure"),
            (Ev::IdleNote, "Notification"),
            (Ev::SubStart, "SubagentStart"),
            (Ev::SubStop, "SubagentStop"),
            (Ev::Compact, "PreCompact"),
            (Ev::End, "SessionEnd"),
        ];
        for (ev, name) in events {
            let bytes = hook(2, ev, "/t/x.jsonl", "Bash", "dock", "toolu_1");
            let v = ccworld_json::parse(std::str::from_utf8(&bytes).unwrap()).unwrap();
            assert_eq!(
                v.get("hook_event_name")
                    .and_then(ccworld_json::Value::as_str),
                Some(name)
            );
            assert_eq!(
                v.get("session_id").and_then(ccworld_json::Value::as_str),
                Some(sid(2).as_str())
            );
        }
    }

    #[test]
    fn only_a_questions_answer_carries_the_questions_id() {
        let id_of = |ev, tool| {
            let bytes = hook(2, ev, "/t/x.jsonl", tool, "dock", "toolu_q");
            let v = ccworld_json::parse(std::str::from_utf8(&bytes).unwrap()).unwrap();
            v.get("tool_use_id")
                .and_then(ccworld_json::Value::as_str)
                .map(str::to_string)
        };
        let asked = id_of(Ev::Question, "AskUserQuestion");
        assert_eq!(asked.as_deref(), Some("toolu_q"));
        assert_eq!(id_of(Ev::Resolve, "AskUserQuestion"), asked);
        for ev in [Ev::Resolve, Ev::ResolveB, Ev::ResolveSub, Ev::ResolveFail] {
            let own = id_of(ev, "Bash");
            assert!(own.is_some() && own != asked, "{ev:?}: {own:?}");
        }
        assert_ne!(id_of(Ev::Resolve, "ExitPlanMode"), asked);
    }

    #[test]
    fn junk_is_never_a_whole_payload_for_the_session() {
        for seed in 0..40 {
            let bytes = hook(0, Ev::Junk(seed), "/t", "Bash", "dock", "toolu_1");
            let ok = std::str::from_utf8(&bytes)
                .ok()
                .and_then(|t| ccworld_json::parse(t).ok())
                .and_then(|v| {
                    v.get("session_id")
                        .and_then(|s| s.as_str().map(str::to_string))
                });
            assert_ne!(ok, Some(sid(0)), "seed {seed}");
        }
    }

    #[test]
    fn transcript_lines_parse_and_damaged_ones_do_not() {
        for line in [
            Line::User,
            Line::Tool,
            Line::Error,
            Line::Limit,
            Line::Compact,
        ] {
            let bytes = transcript(1, line, "2026-01-02T03:00:01.000Z", "dock");
            assert_eq!(bytes.last(), Some(&b'\n'));
            let text = std::str::from_utf8(&bytes).unwrap();
            assert!(ccworld_json::parse(text.trim_end()).is_ok(), "{line:?}");
        }
        let torn = transcript(1, Line::Torn(5), "2026-01-02T03:00:01.000Z", "dock");
        assert!(torn.len() < transcript(1, Line::Tool, "2026-01-02T03:00:01.000Z", "dock").len());
        assert_ne!(torn.last(), Some(&b'\n'));
        let junk = transcript(1, Line::Garbage(9), "x", "dock");
        assert_eq!(junk.split(|b| *b == b'\n').count(), 2);
    }

    #[test]
    fn a_huge_transcript_holds_whole_lines_and_at_least_its_size() {
        let bytes = transcript(0, Line::Huge(64), "2026-01-02T03:00:01.000Z", "dock");
        assert!(bytes.len() >= 64 * 1024);
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.ends_with('\n'));
        assert!(text.lines().all(|l| ccworld_json::parse(l).is_ok()));
    }

    #[test]
    fn torn_text_is_a_proper_prefix_on_a_char_boundary() {
        let text = "ab港cd";
        for seed in 0..50 {
            let cut = torn(text, seed);
            assert!(text.starts_with(&cut) && cut.len() < text.len(), "{cut:?}");
        }
        assert_eq!(torn("", 1), "");
    }
}
