//! A real fleet fed by hand-made session files, events and transcript facts, for the R35, R36
//! and R37 stories that need the model behind the words.

use std::path::PathBuf;

use ccworld::claude::sessions::{SessionFile, SessionStatus};
use ccworld::claude::transcript::{ApiError, QuotaHit, TranscriptFacts};
use ccworld::events::EventLine;
use ccworld::model::fleet::Fleet;
use ccworld::model::types::Snapshot;

/// ccworld's start time in the stories, in milliseconds.
pub(super) const START: u64 = 100_000_000;

/// The session file of process `pid`, busy or idle, started at `started`.
pub(super) fn file(id: &str, pid: u32, busy: bool, started: u64) -> SessionFile {
    SessionFile {
        pid,
        session_id: id.to_owned(),
        cwd: PathBuf::from(format!("/srv/{id}")),
        name: None,
        name_source: None,
        status: Some(if busy {
            SessionStatus::Busy
        } else {
            SessionStatus::Idle
        }),
        started_at_ms: Some(started),
        status_updated_at_ms: None,
    }
}

/// A bare hook event.
pub(super) fn ev(id: &str, ts_ms: u64, event: &str) -> EventLine {
    EventLine {
        ts_ms,
        event: event.to_owned(),
        session_id: id.to_owned(),
        ..EventLine::default()
    }
}

/// One poll with every file's process alive and hooks installed.
pub(super) fn snap(now_ms: u64, files: &[SessionFile], events: Vec<EventLine>) -> Snapshot {
    Snapshot {
        now_ms,
        sessions: files.to_vec(),
        events,
        alive: files.iter().map(|f| f.pid).collect(),
        hooks_installed: true,
        ..Snapshot::default()
    }
}

/// Transcript facts holding one rejected five-hour quota.
pub(super) fn quota(ts_ms: u64, resets_at_s: u64) -> TranscriptFacts {
    TranscriptFacts {
        api_error: Some(ApiError {
            ts_ms,
            kind: "rate_limit".to_owned(),
            quota: Some(QuotaHit {
                window: "five_hour".to_owned(),
                resets_at_s,
            }),
        }),
        ..TranscriptFacts::default()
    }
}

/// A fleet that started at [`START`] with no renames.
pub(super) fn fleet() -> Fleet {
    Fleet::new(std::collections::BTreeMap::new(), START)
}
