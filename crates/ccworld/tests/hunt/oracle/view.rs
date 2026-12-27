//! What the oracle tells the rules about the sessions now: each session's label, state and the
//! states its picture may still show while the app catches up.
//!
//! Must not know: files, the app or the screen.

use ccworld::model::fleet::MAX_SHIPS;
use ccworld::ui::compose::{Fit, fit};

use super::slot::{Cap, Slot};
use super::{ANY, BERTHS, Oracle, SAIL_TICKS, names};
use crate::rules::shown::cap_draws;
use crate::rules::{Known, State, Way};
use crate::steps::{FileKind, Step, Stray};

impl Oracle {
    /// The sessions as the model must have them, with what the screen may show while it
    /// catches up; `None` when the run cannot say.
    pub(crate) fn known(&self) -> Option<Vec<Known>> {
        let reads = fit(self.size.0, self.size.1) == Fit::Fits;
        if self.lost.is_some() || !reads || self.covered() {
            return None;
        }
        let mut out = self.sessions();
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

    /// A ship the cap of twelve (R35) may have hidden sails in from the edge once it surely has a
    /// place, and has no label until it is half in, so it is given the ticks a ship needs to sail
    /// in.
    pub(super) fn count_capped(&mut self) {
        let list = self.sessions();
        let mut at = 0;
        for s in &mut self.slots {
            if s.m.is_none() {
                s.cap = Cap::Draws;
                continue;
            }
            let cap = if cap_draws(at, &list) == Some(true) {
                Cap::Draws
            } else {
                Cap::MayHide
            };
            at += 1;
            if s.cap == Cap::MayHide && cap == Cap::Draws {
                s.wait = s.wait.max(SAIL_TICKS);
            }
            s.cap = cap;
        }
    }

    /// The sessions as the model must have them: first one per slot that has one, in slot
    /// order, then the strays and the ships still sailing off.
    fn sessions(&self) -> Vec<Known> {
        let mut out = Vec::new();
        let there: Vec<Option<u8>> = self
            .slots
            .iter()
            .map(|s| s.m.as_ref().map(|_| s.name))
            .collect();
        let labels = names::labels(&there);
        let crowd = self.crowd();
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
            let mut also = s.raced.clone();
            if moving {
                also.extend(&s.seen);
            }
            also.retain(|x| *x != m.state);
            // A label that may still be the mate's is told by its state too.
            if churning || branchy || !inside.is_empty() {
                also.extend(mates.iter().chain(&inside).flat_map(|o| o.shown()));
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
                    && !crowd.may_drop(m.state)
                    && inside.is_empty(),
                maybe: moving && s.came,
                way: Way::Moored,
            });
        }
        for (n, st) in self.strays.iter().enumerate().filter(|(_, s)| s.there) {
            out.push(Known {
                name: names::base(names::STRAY_NAME + u8::try_from(n).unwrap_or(0))
                    .unwrap_or_default(),
                state: State::Idle,
                selected: false,
                also: Vec::new(),
                settled: st.wait == 0 && self.wait == 0 && crowd.anchorage <= MAX_SHIPS,
                maybe: st.wait > 0,
                way: Way::Moored,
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
                way: Way::Moored,
            });
        }
        out
    }

    /// Where the picture may leave ships out for want of berths: more in a zone than it has (R31).
    /// Only a state the spec lets be left out loses its label check; the count checks and every
    /// other state are still judged.
    fn crowd(&self) -> Crowd {
        let strays = self.strays.iter().filter(|s| s.there).count();
        let states: Vec<State> = self.slots.iter().filter_map(Slot::state).collect();
        let of = |f: fn(State) -> bool| states.iter().filter(|s| f(**s)).count();
        Crowd {
            working: of(|s| matches!(s, State::Working | State::Ended)),
            blocked: of(|s| s == State::Blocked),
            anchorage: of(|s| matches!(s, State::Idle | State::Done | State::Limit)) + strays,
        }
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

    /// The state of each slot's session that is still sailing in after its start, in slot
    /// order; `None` for the rest. The rules are not sure of such a session, so they do not
    /// see its state changes.
    pub(crate) fn arriving(&self) -> Vec<Option<State>> {
        self.slots
            .iter()
            .map(|s| s.state().filter(|_| s.came))
            .collect()
    }

    /// How many ships `step`, taken now, makes sail in or out (a one-shot motion, spec 136): a
    /// session starting where none was, a session going or its file broken, a stray file that
    /// makes one or takes one away, a `/clear` that ends a session and starts another. An oracle
    /// that has lost its say cannot tell, so any such step counts.
    pub(crate) fn ships_moved(&self, step: &Step) -> u32 {
        let here = |slot: &u8| self.state_of(*slot).is_some();
        let unknown = self.lost.is_some();
        match step {
            Step::Start { slot, .. } => u32::from(unknown || !here(slot)),
            Step::Gone { slot, .. }
            | Step::File {
                slot,
                kind: FileKind::Torn(_) | FileKind::Garbage(_),
            } => u32::from(unknown || here(slot)),
            Step::Clear { slot } => 2 * u32::from(unknown || here(slot)),
            Step::Stray { n, shape } => {
                let was = self.strays.get(usize::from(*n)).is_some_and(|s| s.there);
                let makes = matches!(
                    shape,
                    Stray::Exact | Stray::Link | Stray::Early10 | Stray::Twin
                );
                u32::from(makes || was)
            }
            _ => 0,
        }
    }
}

/// How many ships stand in each zone, to tell which may be left out of the picture because
/// their zone is full (R31).
struct Crowd {
    working: usize,
    blocked: usize,
    anchorage: usize,
}

impl Crowd {
    /// Whether a ship in `state` may be undrawn because its zone is full (R31). The cap of
    /// twelve (R35) is judged apart, by `cap_draws`, which ranks the states as the app does.
    fn may_drop(&self, state: State) -> bool {
        let full = self.anchorage > MAX_SHIPS;
        match state {
            State::Working | State::Ended => self.working > MAX_SHIPS,
            State::Blocked => self.blocked > BERTHS,
            State::Idle | State::Limit | State::Done => full,
            State::Error => full || self.working > MAX_SHIPS || self.blocked > BERTHS,
        }
    }
}
