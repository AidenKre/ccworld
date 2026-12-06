//! What the oracle tells the rules about the sessions now: each session's label, state and the
//! states its picture may still show while the app catches up.
//!
//! Must not know: files, the app or the screen.

use ccworld::model::fleet::MAX_SHIPS;
use ccworld::ui::compose::{Fit, fit};

use super::slot::Slot;
use super::{ANY, BERTHS, Oracle, names};
use crate::rules::{Known, State};
use crate::steps::{FileKind, Step, Stray};

impl Oracle {
    /// The sessions as the model must have them, with what the screen may show while it
    /// catches up; `None` when the run cannot say.
    pub(crate) fn known(&self) -> Option<Vec<Known>> {
        let reads = fit(self.size.0, self.size.1, self.caps) == Fit::Coarse;
        if self.lost.is_some() || !reads || self.covered() {
            return None;
        }
        let mut out = Vec::new();
        let there: Vec<Option<u8>> = self
            .slots
            .iter()
            .map(|s| s.m.as_ref().map(|_| s.name))
            .collect();
        let labels = names::labels(&there);
        // More ships than the picture draws (R35), or more blocked than the pier has berths
        // for (R31), leave some without a label: those are judged by count alone.
        let crowded = there.iter().flatten().count()
            + self.strays.iter().filter(|s| s.there).count()
            > MAX_SHIPS
            || self
                .slots
                .iter()
                .filter(|s| s.state() == Some(State::Blocked))
                .count()
                > BERTHS;
        for (i, s) in self.slots.iter().enumerate() {
            let Some(m) = &s.m else { continue };
            let moving = s.wait > 0;
            let base = names::base(s.name);
            // Whoever shares this label, in a slot or on its way out, may change it by coming
            // or going; with a branch known (a transcript line) the label is not the plain one.
            let mates: Vec<&Slot> = self
                .slots
                .iter()
                .enumerate()
                .filter(|(j, o)| *j != i && o.m.is_some() && names::base(o.name) == base)
                .map(|(_, o)| o)
                .collect();
            let ghosted = self
                .ghosts
                .iter()
                .any(|g| g.slot != i && names::base(g.name) == base);
            let branchy = !mates.is_empty() && (s.lines > 0 || mates.iter().any(|o| o.lines > 0));
            let inside = self.enclosing(i, &labels);
            let churning =
                ghosted || (!mates.is_empty() && (moving || mates.iter().any(|o| o.wait > 0)));
            let mut also: Vec<State> = if moving {
                s.seen.iter().copied().filter(|x| *x != m.state).collect()
            } else {
                Vec::new()
            };
            // A label that may still be the mate's is told by its state too.
            if churning || branchy || !inside.is_empty() {
                also.extend(mates.iter().chain(&inside).filter_map(|o| o.state()));
                if ghosted {
                    also.extend(ANY);
                }
                also.retain(|x| *x != m.state);
            }
            also.sort_by_key(|x| *x as u8);
            also.dedup();
            let name = if branchy { base } else { labels[i].clone() };
            out.push(Known {
                name: name.unwrap_or_default(),
                state: m.state,
                selected: false,
                also,
                settled: !moving
                    && self.wait == 0
                    && !churning
                    && !branchy
                    && !crowded
                    && inside.is_empty(),
                maybe: moving && s.came,
            });
        }
        for (n, st) in self.strays.iter().enumerate().filter(|(_, s)| s.there) {
            out.push(Known {
                name: names::base(names::STRAY_NAME + u8::try_from(n).unwrap_or(0))
                    .unwrap_or_default(),
                state: State::Idle,
                selected: false,
                also: Vec::new(),
                settled: st.wait == 0 && self.wait == 0 && !crowded,
                maybe: st.wait > 0,
            });
        }
        for g in &self.ghosts {
            out.push(Known {
                name: names::base(g.name).unwrap_or_default(),
                state: State::Idle,
                selected: false,
                also: ANY.iter().copied().filter(|x| *x != State::Idle).collect(),
                settled: false,
                maybe: true,
            });
        }
        if out.is_empty() {
            return None;
        }
        if let [only] = out.as_mut_slice()
            && !self.moved
            && !only.maybe
        {
            only.selected = true;
        }
        Some(out)
    }

    /// The sessions whose label ends in this one's, as `e` ends `dockside`: a search for `e error`
    /// finds the other's state word, so the other's state may be read as this one's.
    fn enclosing(&self, i: usize, labels: &[Option<String>]) -> Vec<&Slot> {
        let me = labels[i].as_deref().unwrap_or_default();
        self.slots
            .iter()
            .enumerate()
            .filter(|(j, o)| {
                let other = labels[*j].as_deref().unwrap_or_default();
                *j != i && o.m.is_some() && other != me && other.ends_with(me)
            })
            .map(|(_, o)| o)
            .collect()
    }

    /// Whether `step`, taken now, makes a ship sail in or out (a one-shot motion, spec 136):
    /// a session starting where none was, a session going or its file broken, a stray file
    /// that makes one or takes one away. An oracle that has lost its say cannot tell, so any
    /// such step counts.
    pub(crate) fn moves_ships(&self, step: &Step) -> bool {
        let here = |slot: &u8| self.state_of(*slot).is_some();
        let unknown = self.lost.is_some();
        match step {
            Step::Start { slot, .. } => unknown || !here(slot),
            Step::Gone { slot, .. }
            | Step::File {
                slot,
                kind: FileKind::Torn(_) | FileKind::Garbage(_),
            } => unknown || here(slot),
            Step::Stray { n, shape } => {
                let was = self.strays.get(usize::from(*n)).is_some_and(|s| s.there);
                matches!(
                    shape,
                    Stray::Exact | Stray::Link | Stray::Early10 | Stray::Twin
                ) || was
            }
            _ => false,
        }
    }
}
