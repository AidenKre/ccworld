//! Turns the lines of one transcript, a session's own or a subagent's, into the token counts
//! of its replies: the four kinds, the model, the time and whether the request was cold; and
//! finds the lines that mark a compaction.
//!
//! One reply spans several lines that share its `message.id`. In the transcripts looked at
//! they all carry the same counts; should a later one carry more, only the increase is given,
//! as a top-up of the reply.
//!
//! Must not know: which files to read, what a history keeps, pixels.

use std::collections::VecDeque;
use std::mem;
use std::path::Path;

use ccworld_json::{Value, parse};

use super::{SYNTHETIC, is_true, line_type};
use crate::clock::parse_iso_ms;
use crate::text::clean;

/// How many of the latest replies are recognised when one of their lines turns up again.
/// Their lines are together in the transcripts looked at; inline sidechains can interleave.
const REMEMBERED: usize = 32;

/// The longest model name kept, in bytes. The names looked at are under 40.
pub const MAX_MODEL_NAME: usize = 64;

/// Token counts of one request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// `input_tokens`: input neither written to nor read from the cache.
    pub input: u64,
    /// `cache_creation_input_tokens`.
    pub cache_write: u64,
    /// `cache_read_input_tokens`.
    pub cache_read: u64,
    /// `output_tokens`.
    pub output: u64,
}

/// One counted reply, or a top-up of an earlier line's reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// `message.id`.
    pub id: String,
    /// When the line was written, in milliseconds since the epoch.
    pub ts_ms: u64,
    /// The reply's counts; of a top-up, only the increase.
    pub counts: Counts,
    /// [`is_cold`] of the request; `None` also for the first request of its stream and for a
    /// top-up.
    pub cold: Option<bool>,
    /// A subagent wrote it: its file is a subagent's, or the line says `isSidechain`.
    pub subagent: bool,
    /// A later line of the reply given just before, with more tokens: not a new request.
    pub top_up: bool,
    /// The last component of the line's `cwd`, never the path.
    pub cwd_folder: Option<String>,
    /// The line's `cwd`, kept only to look for the repository it is in; never saved or
    /// printed.
    pub cwd: Option<String>,
    /// `message.model` as the transcript names it, if it names one.
    pub model: Option<String>,
}

/// A compaction, as one `compact_boundary` line marks it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compaction {
    /// What the line is known by however many files hold a copy of it: its time and its
    /// `compactMetadata`, which a resumed or forked session copies unchanged.
    pub key: String,
    /// When the line was written, in milliseconds since the epoch.
    pub ts_ms: u64,
}

/// What a reader of one file must be told to resume it part way: which of its streams have
/// had their first request. A subagent's file is one stream, `main`. A session's own file may
/// hold a second one, the `isSidechain` lines older Claude Code wrote inline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamState {
    /// The file's own stream has had a request.
    pub first_seen_main: bool,
    /// The inline sidechain of a session's own file has had one.
    pub first_seen_sidechain: bool,
}

impl Counts {
    /// The counts of a `usage` object; a field that is missing or no whole number is 0.
    pub(super) fn of(usage: &Value) -> Option<Counts> {
        usage.as_object()?;
        let n = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
        Some(Counts {
            input: n("input_tokens"),
            cache_write: n("cache_creation_input_tokens"),
            cache_read: n("cache_read_input_tokens"),
            output: n("output_tokens"),
        })
    }

    /// The tokens the request was sent with: input, cache write and cache read, held at
    /// `u64::MAX`.
    pub(super) fn input_total(&self) -> u64 {
        let total = self.input.saturating_add(self.cache_write);
        total.saturating_add(self.cache_read)
    }

    /// `f` of each kind in `self` and `other`.
    fn zip(self, other: Counts, f: fn(u64, u64) -> u64) -> Counts {
        Counts {
            input: f(self.input, other.input),
            cache_write: f(self.cache_write, other.cache_write),
            cache_read: f(self.cache_read, other.cache_read),
            output: f(self.output, other.output),
        }
    }
}

/// Turns the lines of one file, in order, into replies.
pub struct ReplyReader {
    /// The file is a subagent's own.
    subagent_file: bool,
    /// Which streams have started.
    state: StreamState,
    /// The ids of the latest replies and the most each has shown, newest last.
    recent: VecDeque<(String, Counts)>,
}

impl ReplyReader {
    /// A reader for a file that is a subagent's own or not, picking up from `state`, which is
    /// the default at the start of a file.
    pub fn new(subagent_file: bool, state: StreamState) -> ReplyReader {
        ReplyReader {
            subagent_file,
            state,
            recent: VecDeque::new(),
        }
    }

    /// The reply or top-up `line` adds. `None` for every other line: not an `assistant` one,
    /// damaged, written by Claude Code itself, without `usage`, `message.id` or a time, or a
    /// repeat of a reply already given.
    pub fn line(&mut self, line: &str) -> Option<Reply> {
        if line_type(line) != Some("assistant") {
            return None;
        }
        let v = parse(line).ok()?;
        let message = v.get("message")?;
        let model = message.get("model").and_then(Value::as_str);
        if is_true(v.get("isApiErrorMessage")) || model == Some(SYNTHETIC) {
            return None;
        }
        let counts = Counts::of(message.get("usage")?)?;
        let sidechain = is_true(v.get("isSidechain"));
        // Noted before the id and time are asked for: a request that lacks them is skipped,
        // yet the one after it is not the stream's first.
        let seen = if sidechain && !self.subagent_file {
            &mut self.state.first_seen_sidechain
        } else {
            &mut self.state.first_seen_main
        };
        let first = !mem::replace(seen, true);
        let id = message.get("id")?.as_str()?;
        let ts_ms = parse_iso_ms(v.get("timestamp")?.as_str()?)?;
        let (counts, top_up) = self.news(id, counts)?;
        let cwd = v.get("cwd").and_then(Value::as_str);
        let folder = cwd.and_then(|c| Path::new(c).file_name()?.to_str());
        Some(Reply {
            id: id.to_owned(),
            ts_ms,
            counts,
            cold: is_cold(&counts).filter(|_| !first && !top_up),
            subagent: self.subagent_file || sidechain,
            top_up,
            cwd_folder: folder.map(clean).filter(|f| !f.is_empty()),
            cwd: cwd.filter(|c| !c.is_empty()).map(str::to_owned),
            model: model.map(clean).filter(|m| is_model_name(m)),
        })
    }

    /// What a line of reply `id` showing `counts` adds, and whether it is a top-up. Only the
    /// reply given last is topped up, so a top-up always belongs to the one before it.
    fn news(&mut self, id: &str, counts: Counts) -> Option<(Counts, bool)> {
        if let Some((last, most)) = self.recent.back_mut()
            && last == id
        {
            let more = counts.zip(*most, u64::saturating_sub);
            *most = most.zip(counts, u64::max);
            return (more != Counts::default()).then_some((more, true));
        }
        if self.recent.iter().any(|(seen, _)| seen == id) {
            return None;
        }
        self.recent.push_back((id.to_owned(), counts));
        if self.recent.len() > REMEMBERED {
            self.recent.pop_front();
        }
        Some((counts, false))
    }

    /// What to resume the file with after the lines read so far.
    pub fn state(&self) -> StreamState {
        self.state
    }
}

/// The compaction `line` marks: a `system` line of subtype `compact_boundary` with a
/// `compactMetadata` object and a time, the mark `claude::transcript` reads a compaction's
/// sizes from. `None` for every other line, and for a mark without its metadata or time,
/// which is not counted rather than guessed at.
pub fn compaction(line: &str) -> Option<Compaction> {
    if line_type(line) != Some("system") {
        return None;
    }
    let v = parse(line).ok()?;
    if v.get("subtype")?.as_str()? != "compact_boundary" {
        return None;
    }
    let meta = v
        .get("compactMetadata")
        .filter(|m| m.as_object().is_some())?;
    let ts = v.get("timestamp")?.as_str()?;
    Some(Compaction {
        key: format!("compact_boundary {ts} {}", meta.to_compact()),
        ts_ms: parse_iso_ms(ts)?,
    })
}

/// Whether `name` is kept as a model name: 1 to [`MAX_MODEL_NAME`] bytes of ASCII letters,
/// digits and `._:@/-`. A name is copied into every hour and day its replies fall in, so a
/// longer one, which a line of several MiB can hold, could grow the history past the size it
/// is saved at; its tokens are counted with no model instead.
pub fn is_model_name(name: &str) -> bool {
    (1..=MAX_MODEL_NAME).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:@/-".contains(&b))
}

/// Whether less than half of the request's input came from the cache; `None` when it had no
/// input at all.
pub fn is_cold(c: &Counts) -> Option<bool> {
    let total = c.input_total();
    (total > 0).then(|| c.cache_read.saturating_mul(2) < total)
}

#[cfg(test)]
mod tests;
