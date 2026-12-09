//! Follows one session's transcript, and its subagents' beside it, and keeps the facts.
//!
//! Must not know: state rules, pixels, when to poll.

use std::path::PathBuf;

use super::subagents::Subagents;
use super::{READ_BUDGET, TranscriptFacts, apply_line};
use crate::jsonl::Tail;

/// Follows one transcript and keeps its facts.
pub struct TranscriptReader {
    /// The file, tailed by offset.
    tail: Tail,
    /// What the lines read so far say.
    facts: TranscriptFacts,
    /// `message.id` of the last reply counted.
    last_id: Option<String>,
    /// The transcripts of the session's subagents.
    subagents: Subagents,
}

impl TranscriptReader {
    /// Follows the transcript at `path`, starting `replay_bytes` before its end, and the
    /// subagent transcripts in the folder named for it.
    pub fn open(path: PathBuf, replay_bytes: u64) -> TranscriptReader {
        TranscriptReader {
            subagents: Subagents::beside(&path),
            tail: Tail::from_end(path, replay_bytes),
            facts: TranscriptFacts::default(),
            last_id: None,
        }
    }

    /// Reads at most 4 MiB of new lines from each followed file; true when the facts
    /// changed. A read error reads nothing.
    pub fn poll(&mut self, now_ms: u64) -> bool {
        let lines = self.tail.read_lines(READ_BUDGET).unwrap_or_default();
        let mut changed = false;
        for line in &lines {
            changed |= apply_line(&mut self.facts, line, now_ms, &mut self.last_id);
        }
        changed |= self.subagents.poll(now_ms, &mut self.facts.subagent_output);
        changed
    }

    /// What the transcript says so far.
    pub fn facts(&self) -> &TranscriptFacts {
        &self.facts
    }
}
