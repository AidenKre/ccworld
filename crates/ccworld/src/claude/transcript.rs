//! Reads Claude Code's session transcripts: tails a transcript by byte offset and keeps the
//! few facts ccworld shows or reasons with (model, branch, context, output over time, the last
//! line where a person answered, turn ends, API errors, the last auto-compaction). Of its
//! subagents' transcripts only the recent output is kept.
//!
//! Lines are found by their top-level `type`, which is not the first key: `message` holds a
//! nested `type` on nearly every `assistant` line, so only a depth-aware scan finds the real
//! one. Lines of types that carry no fact are never parsed, and of a huge line only the few
//! members a `user` line is judged by are taken, all in one pass.
//!
//! Must not know: state rules, pixels.

mod api_error;
pub mod cache;
pub mod marks;
mod rate;
mod reader;
mod subagents;
#[cfg(test)]
mod tests;
pub mod tools;
pub mod tree;
pub mod usage;

use std::mem;

use ccworld_json::{Value, parse};

use crate::clock::parse_iso_ms;
use crate::text::clean;
use api_error::api_error;
pub use rate::tokens_per_min;
pub use reader::TranscriptReader;
pub use subagents::{AGENT_RULES, all_agent_files, is_agent_file, subagents_dir};

/// How far back output samples are kept, in milliseconds.
pub const WINDOW_MS: u64 = 5 * 3600 * 1000;
/// The most output samples kept; the oldest go first.
pub const MAX_SAMPLES: usize = 4096;
/// A `user` line longer than this, in bytes, is not parsed whole; tool results reach
/// megabytes and only a few small fields of them matter.
pub const BIG_USER_LINE: usize = 64 * 1024;

/// Bytes read from a transcript per poll.
const READ_BUDGET: u64 = 4 * 1024 * 1024;
/// The start of the text Claude Code writes when the person interrupts a turn.
const INTERRUPT: &str = "[Request interrupted by user";
/// The model name Claude Code gives the lines it writes itself.
const SYNTHETIC: &str = "<synthetic>";

/// A plan-limit hit named in an API error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotaHit {
    /// Name of the window that ran out.
    pub window: String,
    /// When it resets, in seconds since the epoch.
    pub resets_at_s: u64,
}

/// An API error line in a transcript.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiError {
    /// When it happened, in milliseconds since the epoch.
    pub ts_ms: u64,
    /// Kind of error as named by Claude Code.
    pub kind: String,
    /// Set when the error is a plan limit.
    pub quota: Option<QuotaHit>,
}

/// What a transcript says about its session.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TranscriptFacts {
    /// Model name.
    pub model: Option<String>,
    /// Git branch.
    pub branch: Option<String>,
    /// Tokens in the context at the last reply.
    pub context_tokens: Option<u64>,
    /// (`ts_ms`, output tokens) per reply, newest last.
    pub output: Vec<(u64, u64)>,
    /// (`at_ms`, output tokens) per recent reply of the session and its subagents, in no
    /// order, for the rate alone: `at_ms` is when the reply was first read if its line arrived
    /// while the file was followed, else the line's time.
    pub rate_samples: Vec<(u64, u64)>,
    /// Newest main-chain real prompt, or denial or interrupt tool result, in milliseconds.
    pub last_unblock_ms: Option<u64>,
    /// End of the last turn in milliseconds.
    pub last_turn_end_ms: Option<u64>,
    /// Time of the last line in milliseconds.
    pub last_line_ms: Option<u64>,
    /// Latest API error.
    pub api_error: Option<ApiError>,
    /// Token count before the last automatic compaction.
    pub auto_compact_pre_tokens: Option<u64>,
    /// The newest compaction of either kind: (`ts_ms`, tokens before it when stated).
    pub last_compact: Option<(u64, Option<u64>)>,
    /// Time of the newest main-thread `user` line: the next request is sent after it.
    pub last_user_ms: Option<u64>,
    /// The newest main-thread request.
    pub last_request: Option<cache::Request>,
    /// The cache's life as the newest reply that wrote to it said, in milliseconds.
    pub cache_life_ms: Option<u64>,
}

/// The raw JSON text of the value of `key` in the object `line`, found only among the
/// object's own members: never inside a nested value or a string. Surrounding whitespace is
/// trimmed and nothing is parsed. `None` when `line` is not an object, has no such member,
/// or ends before the value does.
pub fn top_level_raw<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let [raw] = top_level_members(line, [key]);
    raw
}

/// What [`top_level_raw`] gives for each of `keys`, found in one pass over `line` that stops
/// once every key has its value. The first of duplicate members counts.
pub fn top_level_members<'a, const N: usize>(
    line: &'a str,
    keys: [&str; N],
) -> [Option<&'a str>; N] {
    let mut out = [None; N];
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    let mut str_start = 0;
    let mut expect_key = false;
    let mut found = None;
    // A value runs from its `:` to the next member boundary, even past a later key, so values
    // of several keys can be open at once.
    let mut starts = [None; N];
    for (i, c) in line.bytes().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if c == b'\\' {
                escaped = true;
            } else if c == b'"' {
                in_str = false;
                if expect_key {
                    expect_key = false;
                    let name = line.get(str_start..i);
                    found = keys.iter().position(|k| Some(*k) == name);
                }
            }
            continue;
        }
        match c {
            b' ' | b'\t' | b'\r' | b'\n' => {}
            _ if depth == 0 && c != b'{' => return out,
            b'"' => {
                in_str = true;
                str_start = i + 1;
            }
            b'{' | b'[' => {
                depth += 1;
                expect_key = depth == 1;
            }
            b':' if depth == 1 => {
                if let Some(k) = found.filter(|&k| out[k].is_none()) {
                    starts[k] = Some(i + 1);
                }
            }
            b',' | b'}' | b']' if depth == 1 => {
                for (k, start) in starts.iter_mut().enumerate() {
                    if let Some(start) = start.take() {
                        out[k] = line.get(start..i).map(str::trim);
                    }
                }
                if c != b',' || out.iter().all(Option::is_some) {
                    return out;
                }
                expect_key = true;
            }
            b'}' | b']' => depth -= 1,
            _ => {}
        }
    }
    out
}

/// The line's top-level `type` without quotes; `None` when there is none or it is not a
/// string free of escapes.
pub fn line_type(line: &str) -> Option<&str> {
    plain_string(top_level_raw(line, "type")?)
}

/// What is wrong with `line` as a transcript line, if anything: `not_an_object` for text that
/// is not a JSON object, `no_type` for an object that names no type. Blank lines are fine.
pub fn line_problem(line: &str) -> Option<&'static str> {
    let text = line.trim();
    if text.is_empty() {
        None
    } else if !text.starts_with('{') {
        Some("not_an_object")
    } else if line_type(text).is_none() {
        Some("no_type")
    } else {
        None
    }
}

/// The text of a raw JSON string that holds no escapes.
fn plain_string(raw: &str) -> Option<&str> {
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains(['"', '\\'])).then_some(inner)
}

/// The members `apply_line` and `user_answered` read from a line over `BIG_USER_LINE`.
const BIG_LINE_KEYS: [&str; 10] = [
    "timestamp",
    "type",
    "toolUseResult",
    "message",
    "origin",
    "isSidechain",
    "isCompactSummary",
    "permissionDecision",
    "toolDenialKind",
    "isMeta",
];

/// A line's top-level members: a short line is scanned once per key asked for, a line over
/// `BIG_USER_LINE` once for all of `BIG_LINE_KEYS`, which are then the only keys it has.
enum Members<'a> {
    /// Scanned on demand.
    Short(&'a str),
    /// The raw value of each of `BIG_LINE_KEYS`.
    Big([Option<&'a str>; 10]),
}

impl<'a> Members<'a> {
    fn of(line: &'a str) -> Members<'a> {
        if line.len() > BIG_USER_LINE {
            Members::Big(top_level_members(line, BIG_LINE_KEYS))
        } else {
            Members::Short(line)
        }
    }

    fn raw(&self, key: &str) -> Option<&'a str> {
        match self {
            Members::Short(line) => top_level_raw(line, key),
            Members::Big(found) => {
                let i = BIG_LINE_KEYS.iter().position(|k| *k == key)?;
                found[i]
            }
        }
    }

    fn field(&self, key: &str) -> Option<Value> {
        parse(self.raw(key)?).ok()
    }
}

/// Applies one transcript line to `f`; returns whether any fact changed. `last_id` is the
/// `message.id` of the last reply counted, since one reply spans several lines. Output
/// samples older than `WINDOW_MS` before `now_ms`, and past `MAX_SAMPLES`, are dropped.
pub fn apply_line(
    f: &mut TranscriptFacts,
    line: &str,
    now_ms: u64,
    last_id: &mut Option<String>,
) -> bool {
    apply(f, line, now_ms, last_id).0
}

/// [`apply_line`], giving also the reply the line is the first to tell of, for the rate.
fn apply(
    f: &mut TranscriptFacts,
    line: &str,
    now_ms: u64,
    last_id: &mut Option<String>,
) -> (bool, Option<rate::Said>) {
    let before = (without_output(f), ends(&f.output));
    let members = Members::of(line);
    let ts = members.field("timestamp");
    let ts = ts.as_ref().and_then(Value::as_str).and_then(parse_iso_ms);
    if ts.is_some() {
        f.last_line_ms = ts;
    }
    let mut said = None;
    match members.raw("type").and_then(plain_string) {
        Some("assistant") => said = apply_assistant(f, line, ts, now_ms, last_id),
        Some("user") => {
            if let Some(ts) = ts.filter(|_| cache::sends_request(line, &members)) {
                cache::note_user(f, ts);
            }
            if let Some(ts) = ts
                && user_answered(line, &members)
            {
                f.last_unblock_ms = Some(ts);
            }
        }
        Some("system") => apply_system(f, line, ts),
        _ => {}
    }
    (before != (without_output(f), ends(&f.output)), said)
}

/// Output tokens of the replies at or after `since_ms`.
pub fn output_since(f: &TranscriptFacts, since_ms: u64) -> u64 {
    f.output
        .iter()
        .filter(|(ts, _)| *ts >= since_ms)
        .map(|(_, n)| n)
        .sum()
}

/// A copy of `f` without its samples, which would be costly to copy for every line.
fn without_output(f: &mut TranscriptFacts) -> TranscriptFacts {
    let output = mem::take(&mut f.output);
    let rate_samples = mem::take(&mut f.rate_samples);
    let copy = f.clone();
    f.output = output;
    f.rate_samples = rate_samples;
    copy
}

/// One output sample: (`ts_ms`, output tokens).
type Sample = (u64, u64);

/// Enough of the samples to see a change: each change pushes one, and pruning drops the first.
fn ends(o: &[Sample]) -> (usize, Option<Sample>, Option<Sample>) {
    (o.len(), o.first().copied(), o.last().copied())
}

/// The parsed value of a top-level member.
fn field(line: &str, key: &str) -> Option<Value> {
    parse(top_level_raw(line, key)?).ok()
}

/// The text of a top-level string member.
fn str_field(line: &str, key: &str) -> Option<String> {
    field(line, key)?.as_str().map(str::to_owned)
}

/// True when `v` is the boolean `true`.
fn is_true(v: Option<&Value>) -> bool {
    v.and_then(Value::as_bool) == Some(true)
}

/// An `assistant` line: errors, model, branch, and one context and sample per reply.
fn apply_assistant(
    f: &mut TranscriptFacts,
    line: &str,
    ts: Option<u64>,
    now_ms: u64,
    last_id: &mut Option<String>,
) -> Option<rate::Said> {
    let v = parse(line).ok()?;
    if is_true(v.get("isSidechain")) {
        return None;
    }
    if let Some(branch) = v.get("gitBranch").and_then(Value::as_str) {
        f.branch = Some(clean(branch)).filter(|b| !b.is_empty());
    }
    if is_true(v.get("isApiErrorMessage")) {
        if let Some(ts) = ts {
            f.api_error = Some(api_error(&v, ts));
        }
        cache::note_failure(f);
        return None;
    }
    let msg = v.get("message")?;
    let model = msg.get("model").and_then(Value::as_str);
    if model == Some(SYNTHETIC) {
        return None;
    }
    if let Some(model) = model {
        f.model = Some(clean(model));
    }
    let id = msg.get("id").and_then(Value::as_str).map(str::to_owned);
    if id.is_some() && id == *last_id {
        return None;
    }
    last_id.clone_from(&id);
    let usage = msg.get("usage").filter(|u| u.as_object().is_some())?;
    let n = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
    let context = n("input_tokens")
        .saturating_add(n("cache_creation_input_tokens"))
        .saturating_add(n("cache_read_input_tokens"));
    f.context_tokens = Some(context);
    let ts = ts?;
    cache::note_reply(f, usage, ts, context);
    push_sample(f, ts, n("output_tokens"), now_ms);
    Some((id, ts, n("output_tokens")))
}

/// Adds a sample, then drops those past the window and the cap.
fn push_sample(f: &mut TranscriptFacts, ts: u64, out: u64, now_ms: u64) {
    f.output.push((ts, out));
    let floor = now_ms.saturating_sub(WINDOW_MS);
    f.output.retain(|(t, _)| *t >= floor);
    let excess = f.output.len().saturating_sub(MAX_SAMPLES);
    f.output.drain(..excess);
}

/// A `system` line: a finished turn, or a compaction and its sizes.
fn apply_system(f: &mut TranscriptFacts, line: &str, ts: Option<u64>) {
    match str_field(line, "subtype").as_deref() {
        Some("turn_duration") if ts.is_some() => f.last_turn_end_ms = ts,
        Some("compact_boundary") => {
            let Some(meta) = field(line, "compactMetadata") else {
                return;
            };
            stamp_compaction(f, &meta, ts);
            let tokens = |k: &str| meta.get(k).and_then(Value::as_u64);
            if let Some(post) = tokens("postTokens") {
                f.context_tokens = Some(post);
                cache::note_compaction(f, post);
            }
            let auto = meta.get("trigger").and_then(Value::as_str) == Some("auto");
            if let Some(pre) = tokens("preTokens").filter(|_| auto) {
                f.auto_compact_pre_tokens = Some(pre);
            }
        }
        _ => {}
    }
}

/// Records a compaction stamped `ts` unless it is older than the one kept. A boundary
/// without a timestamp, or whose `preTokens` is present but not a number, is damaged and
/// leaves the kept one.
fn stamp_compaction(f: &mut TranscriptFacts, meta: &Value, ts: Option<u64>) {
    let (Some(ts), Some(_)) = (ts, meta.as_object()) else {
        return;
    };
    let pre = match meta.get("preTokens") {
        None => None,
        Some(v) => match v.as_u64() {
            Some(n) => Some(n),
            None => return,
        },
    };
    if f.last_compact.is_none_or(|(kept, _)| ts >= kept) {
        f.last_compact = Some((ts, pre));
    }
}

/// Decision 10: a `user` line shows a person answered when it is their own prompt, a tool
/// result they allowed, rejected or cancelled, or their interrupt. A huge line is read field
/// by field from `members`: a top-level `toolUseResult`, or the raw text `"type":"tool_result"`
/// anywhere in `message`, marks a tool result. A tool result's output may quote the interrupt
/// text, so only other lines are searched for it.
fn user_answered(line: &str, members: &Members) -> bool {
    if let Members::Big(_) = members {
        // Matched in the raw text of all of `message`, not only in content items. A quoted
        // string escapes its quotes, so pasted text cannot contain the unescaped marker.
        let result = members.raw("toolUseResult").is_some()
            || members
                .raw("message")
                .is_some_and(|m| m.contains("\"type\":\"tool_result\""));
        let prompt = !result || members.field("origin").is_some();
        let interrupt = !result
            && members
                .raw("message")
                .is_some_and(|m| m.contains(INTERRUPT));
        return answered(&|k| members.field(k), prompt, interrupt);
    }
    let Ok(v) = parse(line) else {
        return false;
    };
    let content = v.get_path(&["message", "content"]);
    let items = content.and_then(Value::as_array).unwrap_or_default();
    let tool_result = items
        .iter()
        .any(|i| i.get("type").and_then(Value::as_str) == Some("tool_result"));
    let interrupt = content
        .into_iter()
        .chain(items.iter().filter_map(|i| i.get("text")))
        .filter_map(Value::as_str)
        .any(|t| t.starts_with(INTERRUPT));
    answered(&|k| v.get(k).cloned(), !tool_result, interrupt)
}

/// The rule behind [`user_answered`], over the line's top-level members from `get`.
/// `prompt` says the line has a prompt's shape.
fn answered(get: &dyn Fn(&str) -> Option<Value>, prompt: bool, interrupt: bool) -> bool {
    let flag = |k: &str| is_true(get(k).as_ref());
    if flag("isSidechain") || flag("isCompactSummary") {
        return false;
    }
    let text = |k: &str, path: &[&str]| {
        get(k).and_then(|v| v.get_path(path).and_then(Value::as_str).map(str::to_owned))
    };
    let by_person = text("permissionDecision", &["source"]).is_some_and(|s| s.starts_with("user_"));
    let denied = matches!(
        text("toolDenialKind", &[]).as_deref(),
        Some("user-rejected" | "cancelled")
    );
    let human = get("origin").is_none_or(|_| text("origin", &["kind"]).as_deref() == Some("human"));
    interrupt || by_person || denied || (prompt && human && !flag("isMeta"))
}
