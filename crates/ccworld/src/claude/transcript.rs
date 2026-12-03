//! Reads Claude Code's session transcripts.
//!
//! Must not know: state rules, pixels.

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
}
