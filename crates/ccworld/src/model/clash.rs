//! Which live sessions edited the same file of late: the newest edits of each, and for each
//! session the one clash its panel names. It works when an edit arrives, a session comes or
//! goes, or a named clash runs out, never for a frame.
//!
//! Must not know: files, pixels, the terminal, the UI.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use crate::events::EventLine;
use crate::events::name::HookEvent;
use crate::model::types::Clash;

mod tangle;
#[cfg(test)]
mod tests;

/// Two edits clash while the older of them is younger than this, in milliseconds.
pub const CLASH_MS: u64 = 30 * 60 * 1000;
/// The most different files remembered per session; the ones edited longest ago go first.
pub const KEPT_FILES: usize = 64;
/// The most bytes of a file's name kept: with the two hashes, the time and the allocator's
/// rounding an edit stays under 100 bytes.
const NAME_BYTES: usize = 48;
/// Files two worktrees change as a matter of course: no weak clash is told of them.
const EXPECTED: [&str; 8] = [
    "Cargo.lock",
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "uv.lock",
    "poetry.lock",
    "go.sum",
    "CHANGELOG.md",
];

/// A session's newest edit of one file.
#[derive(Debug)]
struct Edit {
    file: u64,
    place: Option<u64>,
    at_ms: u64,
    name: Box<str>,
}

/// The edits of the live sessions and the clashes between them.
#[derive(Debug, Default)]
pub(super) struct Clashes {
    edits: BTreeMap<String, Vec<Edit>>,
    /// The clash each session's panel names, by session id.
    found: BTreeMap<String, Clash>,
    /// The sessions `found` was worked out for.
    among: Vec<String>,
    /// An edit arrived since `found` was worked out.
    stale: bool,
}

impl Clashes {
    /// Keeps the edits that `events`, all of session `id`, tell of, subagents' among them.
    pub(super) fn take(&mut self, id: &str, events: &[EventLine]) {
        for ev in events {
            let Some(file) = ev.file.filter(|_| ev.event == HookEvent::PostToolUse) else {
                continue;
            };
            let edits = self.edits.entry(id.to_owned()).or_default();
            keep(edits, file, ev);
            self.stale = true;
        }
    }

    /// Works the clashes out again at `now_ms` if an edit arrived, `live` (the sessions that
    /// can clash) changed, or one of them ran out.
    pub(super) fn settle<'a>(&mut self, now_ms: u64, live: impl Iterator<Item = &'a str> + Clone) {
        let same = self.among.iter().map(String::as_str).eq(live.clone());
        let ran_out = self.found.values().any(|c| now_ms >= c.until_ms);
        if same && !self.stale && !ran_out {
            return;
        }
        self.stale = false;
        self.among = live.map(str::to_owned).collect();
        let mut found = self
            .among
            .iter()
            .filter_map(|id| Some((id.clone(), self.strongest(id, now_ms)?)))
            .collect();
        tangle::number(&self.found, &mut found);
        self.found = found;
    }

    /// How many different files session `id` edited since `since_ms`, and whether it may have
    /// edited more than that: only the newest [`KEPT_FILES`] are remembered.
    pub(super) fn edited(&self, id: &str, since_ms: u64) -> (u32, bool) {
        let edits = self.edits.get(id).map_or(&[][..], Vec::as_slice);
        let count = edits.iter().filter(|e| e.at_ms >= since_ms).count();
        let more = count == KEPT_FILES;
        (u32::try_from(count).unwrap_or(u32::MAX), more)
    }

    /// Forgets the edits of sessions `live` refuses.
    pub(super) fn retain(&mut self, live: impl Fn(&str) -> bool) {
        self.edits.retain(|id, _| live(id));
    }

    /// The clashes still holding at `now_ms`, by the id of the session that is told.
    pub(super) fn holding(&self, now_ms: u64) -> BTreeMap<String, Clash> {
        self.found
            .iter()
            .filter(|(_, c)| now_ms < c.until_ms)
            .map(|(id, c)| (id.clone(), c.clone()))
            .collect()
    }

    /// The clash of session `id` to name: a same file before the same place in another
    /// worktree, then the other session's newest edit. Its tangle is not worked out yet.
    fn strongest(&self, id: &str, now_ms: u64) -> Option<Clash> {
        let fresh = |e: &&Edit| now_ms < e.at_ms.saturating_add(CLASH_MS);
        let mine: Vec<&Edit> = self.edits.get(id)?.iter().filter(fresh).collect();
        let others = self.among.iter().filter(|other| *other != id);
        let mut best: Option<((bool, Reverse<u64>), Clash)> = None;
        for other in others {
            for theirs in self.edits.get(other).into_iter().flatten().filter(fresh) {
                for own in &mine {
                    let Some(weak) = met(own, theirs) else {
                        continue;
                    };
                    let rank = (weak, Reverse(theirs.at_ms));
                    let until_ms = own.at_ms.min(theirs.at_ms).saturating_add(CLASH_MS);
                    let better = best.as_ref().is_none_or(|(held, c)| {
                        rank < *held || (rank == *held && until_ms > c.until_ms)
                    });
                    if better {
                        let clash = Clash {
                            other: other.clone(),
                            file: theirs.name.to_string(),
                            at_ms: theirs.at_ms,
                            until_ms,
                            weak,
                            tangle: 0,
                        };
                        best = Some((rank, clash));
                    }
                }
            }
        }
        best.map(|(_, clash)| clash)
    }
}

/// Whether two sessions' edits clash, and if so whether only weakly: in two worktrees.
fn met(own: &Edit, theirs: &Edit) -> Option<bool> {
    if own.file == theirs.file {
        return Some(false);
    }
    let same_place = own.place.is_some() && own.place == theirs.place;
    (same_place && !EXPECTED.contains(&&*theirs.name)).then_some(true)
}

/// Adds the edit of `file` that `ev` tells of, newest time kept, within [`KEPT_FILES`].
fn keep(edits: &mut Vec<Edit>, file: u64, ev: &EventLine) {
    let edit = Edit {
        file,
        place: ev.place,
        at_ms: ev.ts_ms,
        name: short(ev.detail.as_deref().unwrap_or("a file")),
    };
    if let Some(held) = edits.iter_mut().find(|e| e.file == file) {
        if held.at_ms <= edit.at_ms {
            *held = edit;
        }
    } else if edits.len() < KEPT_FILES {
        // Doubling would hold room for edits never made.
        edits.reserve_exact(1);
        edits.push(edit);
    } else if let Some(oldest) = edits.iter_mut().min_by_key(|e| e.at_ms)
        && oldest.at_ms <= edit.at_ms
    {
        *oldest = edit;
    }
}

/// `name` in at most [`NAME_BYTES`] bytes, ending in `…` when cut.
fn short(name: &str) -> Box<str> {
    if name.len() <= NAME_BYTES {
        return name.into();
    }
    let room = NAME_BYTES - '…'.len_utf8();
    let end = name
        .char_indices()
        .map(|(at, c)| at + c.len_utf8())
        .take_while(|end| *end <= room)
        .last()
        .unwrap_or(0);
    format!("{}…", name.get(..end).unwrap_or_default()).into()
}
