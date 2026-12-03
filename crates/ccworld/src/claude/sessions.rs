//! Reads Claude Code's session files.
//!
//! Must not know: state rules, pixels.

use std::path::PathBuf;

/// The status Claude Code writes in a session file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionStatus {
    /// Running a turn.
    Busy,
    /// Waiting for input.
    Idle,
    /// Any other value.
    Other,
}

/// One session file, with fields absent from the file as `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionFile {
    /// Process id.
    pub pid: u32,
    /// Session id.
    pub session_id: String,
    /// Working directory.
    pub cwd: PathBuf,
    /// Name given to the session.
    pub name: Option<String>,
    /// Where the name came from.
    pub name_source: Option<String>,
    /// Status as written.
    pub status: Option<SessionStatus>,
    /// Start time in milliseconds since the epoch.
    pub started_at_ms: Option<u64>,
    /// Time of the last status change in milliseconds since the epoch.
    pub status_updated_at_ms: Option<u64>,
}
