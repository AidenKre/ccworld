//! Where a bucket's requests went, for `tokens --json` (docs/decisions/0092): by helper, by
//! the size of their context and by what started them. Kept in each bucket's [`Detail`](super::Detail),
//! folded and summed with it.
//!
//! Pure model: no files, no clock, no JSON. Only names that passed the kept-name rule, counts
//! and hashes: never a path or any text of a session.
//!
//! Must not know: how transcripts are read, the file format, pixels.

use std::collections::{BTreeMap, BTreeSet};

use super::{Counts, History, Reply, SessionHistory, add_counts};
use crate::claude::transcript::marks::Starter;
use crate::claude::transcript::tools::{ToolCall, ToolResult};

/// The most helpers a session keeps apart; the usage of any more is summed under [`MORE`].
pub const MAX_HELPERS: usize = 100;

/// The most tool names a session keeps apart; the calls and results of any more are summed
/// under [`MORE`]. Names come from the transcript, and one naming thousands of tools must not
/// grow the history toward its cap.
pub const MAX_TOOLS: usize = 100;

/// The key and label of the helpers past [`MAX_HELPERS`], and the name of the tools past
/// [`MAX_TOOLS`].
pub const MORE: &str = "more";

/// What a label or a model that is not known, or not kept, is shown as.
pub const UNKNOWN: &str = "unknown";

/// A tool result over this many tokens (bytes divided by 4) is a large one.
pub const LARGE_RESULT: u64 = 10_000;

/// The most files a session remembers having read. Past it a file not yet read is not
/// remembered, so its later reads are not counted as repeats: the set is saved with the
/// session, and one that reads many thousands of files must not grow the history past its cap.
pub const MAX_READ_FILES: usize = 4096;

/// The lower bounds of the context sizes a request is counted under: under 50,000, from
/// 50,000, from 100,000, and over 150,000.
pub const CONTEXT_EDGES: [u64; 3] = [50_000, 100_000, 150_001];

/// One helper's usage.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HelperUse {
    /// Its `agentType`, or [`UNKNOWN`]; [`MORE`] for the helpers past the cap.
    pub label: String,
    /// The model its replies name, or its meta file does; [`UNKNOWN`] when neither does, or,
    /// under [`MORE`], when the helpers summed there name more than one.
    pub model: String,
    /// Its four kinds.
    pub counts: Counts,
    /// Its replies, each once.
    pub requests: u64,
}

impl HelperUse {
    /// Adds `other`'s counts and requests. A label or model this one does not know is taken
    /// from `other`; two different models make it [`UNKNOWN`].
    pub fn add(&mut self, other: &HelperUse) {
        for (mine, theirs) in [
            (&mut self.label, &other.label),
            (&mut self.model, &other.model),
        ] {
            if mine.is_empty() || mine == UNKNOWN {
                mine.clone_from(theirs);
            } else if theirs != mine && theirs != UNKNOWN {
                UNKNOWN.clone_into(mine);
            }
        }
        add_counts(&mut self.counts, &other.counts);
        self.requests = self.requests.saturating_add(other.requests);
    }
}

/// Requests and their four kinds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Use {
    /// Replies, each once.
    pub requests: u64,
    /// Their four kinds, top-ups included.
    pub counts: Counts,
}

impl Use {
    /// Adds `other` field by field.
    pub fn add(&mut self, other: &Use) {
        self.requests = self.requests.saturating_add(other.requests);
        add_counts(&mut self.counts, &other.counts);
    }
}

/// What one bucket's requests went to, beside its [`Detail`](super::Detail)'s counts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spend {
    /// By helper: the hash of its transcript's name in hex, or [`MORE`].
    pub helpers: BTreeMap<String, HelperUse>,
    /// Requests by the size of their context (input, cache write and cache read): under
    /// 50,000, from 50,000, from 100,000 and over 150,000.
    pub context: [u64; 4],
    /// The largest context of a request.
    pub largest: u64,
    /// Requests and kinds by what started them, in the order of [`Starter::ALL`].
    pub started_by: [Use; 4],
    /// By tool name, or [`UNKNOWN`].
    pub tools: BTreeMap<String, ToolUse>,
    /// `Read` calls on a file the session had already read.
    pub repeat_reads: u64,
}

/// One tool's calls and results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolUse {
    /// Its calls, each once.
    pub calls: u64,
    /// The size of its results in tokens, as their bytes divided by 4.
    pub result_tokens: u64,
    /// Its results over [`LARGE_RESULT`] tokens.
    pub large_results: u64,
}

impl ToolUse {
    /// Adds `other` field by field.
    pub fn add(&mut self, other: &ToolUse) {
        self.calls = self.calls.saturating_add(other.calls);
        self.result_tokens = self.result_tokens.saturating_add(other.result_tokens);
        self.large_results = self.large_results.saturating_add(other.large_results);
    }
}

impl Spend {
    /// Adds `other`: counts summed, the largest context the larger of the two.
    pub fn add(&mut self, other: &Spend) {
        for (key, helper) in &other.helpers {
            self.helpers.entry(key.clone()).or_default().add(helper);
        }
        for (mine, theirs) in self.context.iter_mut().zip(other.context) {
            *mine = mine.saturating_add(theirs);
        }
        self.largest = self.largest.max(other.largest);
        for (mine, theirs) in self.started_by.iter_mut().zip(&other.started_by) {
            mine.add(theirs);
        }
        for (name, used) in &other.tools {
            self.tools.entry(name.clone()).or_default().add(used);
        }
        self.repeat_reads = self.repeat_reads.saturating_add(other.repeat_reads);
    }
}

/// Which size a context of `tokens` is counted under, as an index of [`Spend::context`].
pub fn context_size(tokens: u64) -> usize {
    CONTEXT_EDGES.iter().filter(|edge| tokens >= **edge).count()
}

/// A helper as one of its replies names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Helper {
    /// The hash of its transcript's file name, in hex.
    pub key: String,
    /// Its `agentType`, if its meta file gives a kept one.
    pub label: Option<String>,
    /// The model its meta file names, if a kept one; the reply's own model comes first.
    pub model: Option<String>,
}

impl History {
    /// Adds what `reply`, already counted into `session`, spent: its starter's share, its
    /// context's size and, for a helper's reply, the helper's. A top-up adds its counts only.
    pub fn add_spend(
        &mut self,
        session: &str,
        reply: &Reply,
        starter: Starter,
        helper: Option<&Helper>,
    ) {
        let requests = u64::from(!reply.top_up);
        let hour = reply.ts_ms / 1000 / 3600 * 3600;
        let held = self.sessions.entry(session.to_owned()).or_default();
        let key = helper.map(|h| session_key(held, hour, &h.key, MAX_HELPERS, |s| &s.helpers));
        let spend = &mut held.hour_detail.entry(hour).or_default().spend;
        spend.started_by[starter.index()].add(&Use {
            requests,
            counts: reply.counts,
        });
        if !reply.top_up {
            let c = &reply.counts;
            let tokens = c
                .input
                .saturating_add(c.cache_write)
                .saturating_add(c.cache_read);
            spend.context[context_size(tokens)] += 1;
            spend.largest = spend.largest.max(tokens);
        }
        if let (Some(helper), Some(key)) = (helper, key) {
            let name = |n: Option<&String>| n.cloned().unwrap_or_else(|| UNKNOWN.to_owned());
            let label = if key == MORE {
                MORE.to_owned()
            } else {
                name(helper.label.as_ref())
            };
            let used = HelperUse {
                label,
                model: name(reply.model.as_ref().or(helper.model.as_ref())),
                counts: reply.counts,
                requests,
            };
            spend.helpers.entry(key).or_default().add(&used);
        }
    }
}

impl History {
    /// Adds `call`, already admitted, to `session` in the hour of its time; a `Read` of a file
    /// the session read before is a repeat.
    pub fn add_tool_call(&mut self, session: &str, call: &ToolCall) {
        let held = self.sessions.entry(session.to_owned()).or_default();
        let repeat = call.file.is_some_and(|file| {
            let known = held.read_files.contains(&file);
            if !known && held.read_files.len() < MAX_READ_FILES {
                held.read_files.insert(file);
            }
            known
        });
        let hour = call.ts_ms / 1000 / 3600 * 3600;
        let name = session_key(held, hour, &call.name, MAX_TOOLS, |s| &s.tools);
        let spend = &mut held.hour_detail.entry(hour).or_default().spend;
        spend.repeat_reads += u64::from(repeat);
        spend.tools.entry(name).or_default().calls += 1;
    }

    /// Adds `result`, already admitted, of a call to the tool `name`, to `session` in the hour
    /// of its time.
    pub fn add_tool_result(&mut self, session: &str, name: &str, result: &ToolResult) {
        let tokens = result.bytes / 4;
        let used = ToolUse {
            calls: 0,
            result_tokens: tokens,
            large_results: u64::from(tokens > LARGE_RESULT),
        };
        let hour = result.ts_ms / 1000 / 3600 * 3600;
        let held = self.sessions.entry(session.to_owned()).or_default();
        let name = session_key(held, hour, name, MAX_TOOLS, |s| &s.tools);
        let spend = &mut held.hour_detail.entry(hour).or_default().spend;
        spend.tools.entry(name).or_default().add(&used);
    }
}

/// The key `key` is kept under in `held`, whose spend `of` maps by key: itself if a bucket
/// of the session holds it already or fewer than `cap` keys, [`MORE`] aside, are held;
/// otherwise [`MORE`]. The bucket of `hour` is looked in first, since a helper's or a tool's
/// replies mostly follow one another within the hour.
fn session_key<V>(
    held: &SessionHistory,
    hour: u64,
    key: &str,
    cap: usize,
    of: impl Fn(&Spend) -> &BTreeMap<String, V>,
) -> String {
    let current = held.hour_detail.get(&hour).into_iter();
    let all = current
        .chain(held.hour_detail.values())
        .chain(held.day_detail.values());
    kept_key(key, cap, all.map(|d| of(&d.spend)))
}

/// The key `key` is kept under, given the maps of a session's buckets: itself if one of them
/// holds it or fewer than `cap` keys, [`MORE`] aside, are held between them; otherwise
/// [`MORE`]. The maps after the first that holds `key` are not read.
fn kept_key<'a, V: 'a>(
    key: &str,
    cap: usize,
    maps: impl Iterator<Item = &'a BTreeMap<String, V>>,
) -> String {
    let mut held = BTreeSet::new();
    for map in maps {
        if map.contains_key(key) {
            return key.to_owned();
        }
        held.extend(map.keys().filter(|k| *k != MORE));
    }
    if held.len() < cap {
        key.to_owned()
    } else {
        MORE.to_owned()
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tool_tests;
