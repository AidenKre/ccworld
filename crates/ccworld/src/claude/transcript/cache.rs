//! The prompt cache of a session's own thread, as its transcript shows it: when the last main
//! request was sent, how many tokens it sent and how long the cache lives after it. A
//! subagent's requests keep only its own cache warm, so they are not counted here.
//!
//! Must not know: what is drawn for a cold cache, which files are read.

use ccworld_json::Value;

use super::{INTERRUPT, Members, TranscriptFacts, parse};

/// The life of a cache written as `ephemeral_1h_input_tokens`, in milliseconds.
const ONE_HOUR_MS: u64 = 3_600_000;
/// The life of a cache written as `ephemeral_5m_input_tokens`, in milliseconds.
const FIVE_MINUTES_MS: u64 = 300_000;

/// The last request of the session's own thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// When it was sent: the time of the line it answered, or of its reply when no such line
    /// came after the reply before. The cache's life counts from here.
    pub sent_ms: u64,
    /// When its reply was written.
    pub reply_ms: u64,
    /// The tokens it sent: input, cache write and cache read together.
    pub tokens: u64,
    /// `sent_ms` as it was before the prompt that is still unanswered restarted it, which is
    /// where the clock goes back to if that request fails; equal to `sent_ms` otherwise.
    pub before_ms: u64,
}

/// The start of the text Claude Code writes for the output of a local command.
const LOCAL_OUTPUT: [&str; 2] = ["<local-command-stdout>", "<local-command-stderr>"];

/// The life of the cache a reply's `usage` wrote, in milliseconds: the hour when it wrote any
/// tokens to the one-hour cache, whatever else it wrote beside them, else five minutes; `None`
/// when it wrote none.
pub fn life_ms(usage: &Value) -> Option<u64> {
    let made = usage.get("cache_creation")?;
    let wrote = |key: &str| made.get(key).and_then(Value::as_u64).unwrap_or(0);
    let (hour, five) = (
        wrote("ephemeral_1h_input_tokens"),
        wrote("ephemeral_5m_input_tokens"),
    );
    // Both can be written at once. A session that has the hour cache writes its prefix there and
    // only a tail to the short one, so the count of tokens written says nothing about the life.
    if hour > 0 {
        Some(ONE_HOUR_MS)
    } else if five > 0 {
        Some(FIVE_MINUTES_MS)
    } else {
        None
    }
}

/// Notes a main-thread reply written at `reply_ms` with `usage`, which sent `tokens`.
pub(super) fn note_reply(f: &mut TranscriptFacts, usage: &Value, reply_ms: u64, tokens: u64) {
    if let Some(life) = life_ms(usage) {
        f.cache_life_ms = Some(life);
    }
    let after = f.last_request.map_or(0, |r| r.reply_ms);
    let asked = f.last_user_ms.filter(|&u| u > after && u <= reply_ms);
    f.last_request = Some(Request {
        sent_ms: asked.unwrap_or(reply_ms),
        reply_ms,
        tokens,
        before_ms: asked.unwrap_or(reply_ms),
    });
}

/// Notes a main-thread `user` line at `ts` that [`sends_request`]. One newer than the last reply
/// sends a request: the clock restarts at it, and goes back if [`note_failure`] follows.
pub(super) fn note_user(f: &mut TranscriptFacts, ts: u64) {
    f.last_user_ms = Some(ts);
    if let Some(r) = f.last_request.as_mut().filter(|r| ts > r.reply_ms) {
        if r.sent_ms <= r.reply_ms {
            r.before_ms = r.sent_ms;
        }
        r.sent_ms = ts;
    }
}

/// Notes an API error on the main thread: the request that failed refreshed nothing, so the
/// clock goes back to where the last request that was answered left it.
pub(super) fn note_failure(f: &mut TranscriptFacts) {
    if let Some(r) = f.last_request.as_mut().filter(|r| r.sent_ms > r.reply_ms) {
        r.sent_ms = r.before_ms;
    }
}

/// Whether a `user` line starts a request: a prompt or a tool result of the main thread. Not a
/// subagent's line, a meta line, the summary a compaction leaves, the output of a local command or
/// an interrupt: Claude Code sends nothing for those, so they refresh no cache.
pub(super) fn sends_request(line: &str, members: &Members) -> bool {
    let flag = |k: &str| members.raw(k) == Some("true");
    if flag("isSidechain") || flag("isMeta") || flag("isCompactSummary") {
        return false;
    }
    // A tool result may quote any text; it is a result, and the next request follows it.
    if members.raw("toolUseResult").is_some() {
        return true;
    }
    let said = |t: &str| t.starts_with(INTERRUPT) || LOCAL_OUTPUT.iter().any(|o| t.starts_with(o));
    match members {
        // A huge line is not parsed: its text is searched, as `user_answered` does.
        Members::Big(_) => !members
            .raw("message")
            .is_some_and(|m| m.contains(INTERRUPT) || LOCAL_OUTPUT.iter().any(|o| m.contains(o))),
        Members::Short(_) => {
            let Ok(v) = parse(line) else {
                return true;
            };
            let content = v.get_path(&["message", "content"]);
            let items = content.and_then(Value::as_array).unwrap_or_default();
            !content
                .into_iter()
                .chain(items.iter().filter_map(|i| i.get("text")))
                .filter_map(Value::as_str)
                .any(said)
        }
    }
}

/// Notes a compaction that left `post` tokens: the next message reads those, not the history.
pub(super) fn note_compaction(f: &mut TranscriptFacts, post: u64) {
    if let Some(r) = f.last_request.as_mut() {
        r.tokens = post;
    }
}
