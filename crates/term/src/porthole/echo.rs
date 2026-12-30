//! When the porthole's thread reads the screen again by itself after it put something into a
//! window: soon, and a few more times at short steps, until the program has drawn it.
//!
//! A read is never put off by what is sent after it was due to happen, so that steady typing
//! cannot starve the picture. What was read is kept as a hash alone, to tell a changed screen
//! from the same one.
//!
//! Must not know: windows, sockets, the app's types.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use crate::pane::ScreenText;

/// How long after a send each early read is made. A program that echoes what is typed has
/// drawn it within a few tens of milliseconds; a read costs under one.
const STEPS: [Duration; 4] = [
    Duration::from_millis(5),
    Duration::from_millis(12),
    Duration::from_millis(25),
    Duration::from_millis(40),
];
/// A change seen this long after the latest send holds what that send did, and ends the early
/// reads; one seen sooner may be an earlier send's.
const DRAWN: Duration = Duration::from_millis(20);

/// The reads owed after a send or a scroll.
#[derive(Debug, Default)]
pub(super) struct Echo {
    /// When the next read is due.
    pub(super) due: Option<Instant>,
    /// When the latest keys or paste were sent; none once their reads are over.
    sent: Option<Instant>,
    /// Whether a screen was passed on since then.
    told: bool,
    /// The hash of the screen passed on last.
    shown: u64,
}

impl Echo {
    /// Keys or a paste went out at `now`: the screen is read early and again, and last once
    /// `settle` has passed.
    pub(super) fn sent(&mut self, now: Instant, settle: Duration) {
        self.sent = Some(now);
        self.told = false;
        self.sooner(now + STEPS[0].min(settle));
    }

    /// A read is owed at `at`, or at once if one is already due before it.
    pub(super) fn sooner(&mut self, at: Instant) {
        self.due = Some(self.due.map_or(at, |due| due.min(at)));
    }

    /// Nothing more is owed.
    pub(super) fn drop_all(&mut self) {
        self.due = None;
        self.sent = None;
    }

    /// Takes a screen read from `begun` on, and says whether to pass it on: one that changed
    /// always is, and so is the last of the reads after a send that nothing came of. `asked`
    /// says it was asked for, and is then passed on whatever it holds.
    pub(super) fn read(
        &mut self,
        screen: &ScreenText,
        begun: Instant,
        settle: Duration,
        asked: bool,
    ) -> bool {
        let mut hasher = DefaultHasher::new();
        screen.hash(&mut hasher);
        let changed = hasher.finish() != std::mem::replace(&mut self.shown, hasher.finish());
        let age = self.sent.map(|sent| begun.saturating_duration_since(sent));
        let over = age.is_none_or(|age| age >= settle || (changed && age >= DRAWN));
        let pass = asked || changed || (over && !self.told);
        self.told |= pass;
        if over {
            self.sent = None;
        }
        // A read asked for in between leaves what is owed, unless it was the last of them.
        if !asked || (over && self.due.is_some_and(|due| due <= begun)) {
            self.due = None;
        }
        if let Some(sent) = self.sent {
            let next = STEPS.iter().copied().find(|&step| sent + step > begun);
            self.sooner(sent + next.unwrap_or(settle).min(settle));
        }
        pass
    }
}
