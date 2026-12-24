//! The size of the turn each finished session ended: its time from the tracker, its files from
//! the edits kept for clashes.
//!
//! Must not know: files, pixels, the terminal, the UI.

use std::collections::BTreeMap;

use super::Fleet;
use crate::model::types::TurnSize;

#[cfg(test)]
mod tests;

impl Fleet {
    /// The sizes of the finished turns that are known, by session id.
    pub(super) fn turn_sizes(&self) -> BTreeMap<String, TurnSize> {
        let sizes = self.trackers.iter().filter_map(|(id, tracker)| {
            let (start, end) = tracker.finished_turn()?;
            let (files, more) = self.clashes.edited(id, start);
            let size = TurnSize {
                took_ms: end.saturating_sub(start),
                files,
                more,
            };
            Some((id.clone(), size))
        });
        sizes.collect()
    }
}
