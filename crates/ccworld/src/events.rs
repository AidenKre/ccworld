//! ccworld's event line format (ADR 0005): append, tail and prune.
//!
//! Must not know: Claude Code's hook JSON.

pub mod reader;

/// One line of ccworld's event files. `seq` is the append order, set by the reader.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct EventLine {
    /// Time in milliseconds since the epoch.
    pub ts_ms: u64,
    /// Append order.
    pub seq: u64,
    /// Event name.
    pub event: String,
    /// Session id.
    pub session_id: String,
    /// Subagent id, when the event came from a subagent.
    pub agent_id: Option<String>,
    /// Tool name.
    pub tool: Option<String>,
    /// Id of the tool call.
    pub tool_use_id: Option<String>,
    /// Short detail text.
    pub detail: Option<String>,
    /// Notification text.
    pub note: Option<String>,
    /// Error text.
    pub error: Option<String>,
    /// Source of a session start.
    pub source: Option<String>,
    /// Background tasks running.
    pub background_tasks: u32,
    /// Path of the transcript file.
    pub transcript_path: Option<String>,
}
