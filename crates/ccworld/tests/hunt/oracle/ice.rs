//! What the oracle says about the sea ice: the plan usage the snapshot files hold, and when the
//! ice the sea shows moves (spec R36, 136: sea ice is a one-shot motion, a snap on a rise, a thaw
//! on a fall). The motion is an event for rule 6; this module only says when one began.
//!
//! Must not know: files, the app's state or the screen.

use std::collections::BTreeMap;

use ccworld::claude::statusline_input::StatuslineSnapshot;
use ccworld::model::types::Usage;
use ccworld::prefs::SeaIce;
use ccworld::statusline::{MAX_SNAPSHOT, decode_snapshot};
use ccworld::ui::compose::ice_share;

use super::Oracle;
use crate::rules::State;

/// The choices the person may have made, in the order of [`CHOICES`].
const CHOICES: [SeaIce; 3] = [SeaIce::Auto, SeaIce::FiveHour, SeaIce::SevenDay];

/// The snapshot files the steps left, by slot, and the ice last shown.
#[derive(Default)]
pub(super) struct Ice {
    /// What each slot's snapshot file says, when the app can read it.
    files: BTreeMap<u8, StatuslineSnapshot>,
    /// The ice the sea showed at the last look, by choice, and the choice then in force; `None`
    /// before the first.
    shown: Option<([u16; 3], usize)>,
}

impl Ice {
    /// A new app has looked at nothing yet.
    pub(super) fn forget(&mut self) {
        self.shown = None;
    }

    /// The snapshot file of `slot` is replaced by `text`; a file the app cannot read is not used.
    pub(super) fn write(&mut self, slot: u8, text: &str) {
        let read = u64::try_from(text.len()).is_ok_and(|n| n <= MAX_SNAPSHOT);
        match decode_snapshot(text).filter(|_| read) {
            Some(s) => self.files.insert(slot, s),
            None => self.files.remove(&slot),
        };
    }

    /// The ice each choice shows at `now_ms` with the ice starting at `start` percent: the newest
    /// snapshot's usage, less the windows that reset by then, and the whole sea when a plan limit
    /// holds.
    fn targets(&self, now_ms: u64, limited: bool, start: u8) -> [u16; 3] {
        let newest = self.files.values().max_by_key(|s| (s.ts_ms, &s.session_id));
        let mut usage = newest.map_or_else(Usage::default, |s| s.usage.clone());
        for w in [&mut usage.five_hour, &mut usage.seven_day] {
            if w.as_ref()
                .is_some_and(|w| w.resets_at_s.saturating_mul(1000) <= now_ms)
            {
                *w = None;
            }
        }
        let any = usage.five_hour.is_some() || usage.seven_day.is_some();
        let usage: Option<&Usage> = any.then_some(&usage);
        CHOICES.map(|c| {
            if limited {
                ccworld::world::ice::ICE_FULL
            } else {
                ice_share(usage, None, c, start)
            }
        })
    }
}

impl Oracle {
    /// Whether the ice the sea shows moved since the last look, which makes a one-shot event for
    /// rule 6. When the settings are beyond the oracle the choice is unknown, so a move of any
    /// choice's ice counts, and so is the start: a start of 0 moves the ice on every change of
    /// usage that moves it at any start.
    pub(crate) fn ice_moved(&mut self) -> bool {
        let limited = self.slots.iter().any(|s| s.state() == Some(State::Limit));
        let start = if self.screen.is_some() {
            self.prefs.ice_start
        } else {
            0
        };
        let now = self.ice.targets(self.now, limited, start);
        let at = CHOICES
            .iter()
            .position(|c| *c == self.prefs.sea_ice)
            .unwrap_or(0);
        let Some((before, was)) = self.ice.shown.replace((now, at)) else {
            return false;
        };
        if self.screen.is_none() {
            now != before
        } else {
            now[at] != before[was]
        }
    }
}
