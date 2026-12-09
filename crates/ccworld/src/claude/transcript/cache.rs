//! The prompt cache of a session's own thread, as its transcript shows it: when the last main
//! request was sent, how many tokens it sent and how long the cache lives after it. A
//! subagent's requests keep only its own cache warm, so they are not counted here.
//!
//! Must not know: what is drawn for a cold cache, which files are read.

use ccworld_json::Value;

use super::TranscriptFacts;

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
}

/// The life of the cache a reply's `usage` wrote, in milliseconds; `None` when it wrote none.
pub fn life_ms(usage: &Value) -> Option<u64> {
    let made = usage.get("cache_creation")?;
    let wrote = |key: &str| made.get(key).and_then(Value::as_u64).unwrap_or(0) > 0;
    if wrote("ephemeral_1h_input_tokens") {
        Some(ONE_HOUR_MS)
    } else if wrote("ephemeral_5m_input_tokens") {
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
    });
}
