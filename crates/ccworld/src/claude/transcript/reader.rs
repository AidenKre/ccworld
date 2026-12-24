//! Follows one session's transcript, and its subagents' beside it, and keeps the facts.
//!
//! Must not know: state rules, pixels, when to poll.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::rate::{self, Counted, SPAN_MS};
use super::subagents::Subagents;
use super::{READ_BUDGET, TranscriptFacts, apply, line_problem};
use crate::debug::{self, Level};
use crate::jsonl::Tail;
use crate::jsonl::trace::{bad_line, read_result};

/// Follows one transcript and keeps its facts.
pub struct TranscriptReader {
    /// The file, tailed by offset.
    tail: Tail,
    /// What the lines read so far say.
    facts: TranscriptFacts,
    /// `message.id` of the last reply counted.
    last_id: Option<String>,
    /// The session's own replies the rate has taken.
    counted: Counted,
    /// The transcripts of the session's subagents.
    subagents: Subagents,
    /// The kind of the read error the last poll met, so it is told to the log once.
    failing: Option<ErrorKind>,
    /// When the last poll was.
    polled_ms: Option<u64>,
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
            counted: Counted::new(),
            failing: None,
            polled_ms: None,
        }
    }

    /// Reads at most 4 MiB of new lines from each followed file; true when the facts
    /// changed. After a read error the lines read before it are kept, and the next poll goes
    /// on from there.
    pub fn poll(&mut self, now_ms: u64) -> bool {
        // What the first read of a file finds was already there; what a later one finds arrived
        // while it was followed. After a stop or a sleep longer than the rate's span, what
        // has piled up is not the last minute's output, so it counts at its own times.
        let followed = self
            .polled_ms
            .is_some_and(|at| now_ms.saturating_sub(at) <= SPAN_MS);
        self.polled_ms = Some(now_ms);
        let arrived = followed && self.tail.has_read();
        rate::forget(&mut self.counted, &mut self.facts.rate_samples, now_ms);
        let warned = debug::enabled(Level::Warn).then(|| self.tail.path().to_path_buf());
        let mut changed = false;
        let read = self.tail.each_line(READ_BUDGET, &mut |n, line| {
            if let Some(path) = &warned
                && let Some(kind) = line_problem(line)
            {
                bad_line("transcript", path, n, kind);
            }
            let (news, said) = apply(&mut self.facts, line, now_ms, &mut self.last_id);
            changed |= news;
            if let Some(said) = said {
                let samples = &mut self.facts.rate_samples;
                changed |= rate::count(&mut self.counted, samples, said, arrived, now_ms);
            }
        });
        read_result("transcript", self.tail.path(), &mut self.failing, &read);
        let line_ms = self.facts.last_line_ms;
        let facts = &mut self.facts;
        changed |= self.subagents.poll(
            now_ms,
            followed,
            &mut facts.rate_samples,
            &mut facts.last_line_ms,
        );
        changed || facts.last_line_ms != line_ms
    }

    /// The transcript followed.
    pub fn path(&self) -> &Path {
        self.tail.path()
    }

    /// What the transcript says so far.
    pub fn facts(&self) -> &TranscriptFacts {
        &self.facts
    }
}
