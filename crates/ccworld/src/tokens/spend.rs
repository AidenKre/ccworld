//! Where a bucket's requests went, for `tokens --json` (docs/decisions/0092): by helper, by
//! the size of their context and by what started them. Kept in each bucket's [`Detail`],
//! folded and summed with it.
//!
//! Pure model: no files, no clock, no JSON. Only names that passed the kept-name rule, counts
//! and hashes: never a path or any text of a session.
//!
//! Must not know: how transcripts are read, the file format, pixels.

use std::collections::BTreeMap;

use super::{Counts, Detail, History, Reply, add_counts};
use crate::claude::transcript::marks::Starter;

/// The most helpers a session keeps apart; the usage of any more is summed under [`MORE`].
pub const MAX_HELPERS: usize = 100;

/// The key and label of the helpers past [`MAX_HELPERS`].
pub const MORE: &str = "more";

/// What a label or a model that is not known, or not kept, is shown as.
pub const UNKNOWN: &str = "unknown";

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

/// What one bucket's requests went to, beside its [`Detail`]'s counts.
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
        let key = helper.map(|h| {
            let known = held
                .hour_detail
                .values()
                .chain(held.day_detail.values())
                .any(|d| d.spend.helpers.contains_key(&h.key));
            if known
                || helper_count(held.hour_detail.values().chain(held.day_detail.values()))
                    < MAX_HELPERS
            {
                h.key.clone()
            } else {
                MORE.to_owned()
            }
        });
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

/// How many helpers, [`MORE`] aside, the details name between them.
fn helper_count<'a>(details: impl Iterator<Item = &'a Detail>) -> usize {
    let mut keys: Vec<&String> = details
        .flat_map(|d| d.spend.helpers.keys())
        .filter(|k| *k != MORE)
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys.len()
}

#[cfg(test)]
mod tests;
