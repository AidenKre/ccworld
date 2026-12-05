//! What the run itself knows about its sessions, for the rules that compare the screen with
//! the model. It follows only the simple steps (a session starts, is prompted, waits on a
//! permission, a question or a plan, goes on); one step of any other kind and it says nothing
//! for the rest of the run, because the answer is no longer certain.
//!
//! Must not know: files, the app or the screen.

use super::steps::{Ev, NAMES, SIZE, Step};
use crate::rules::{Known, State};

/// Sessions the oracle follows, by slot.
const SLOTS: usize = 3;
/// Ticks after the last change before the screen is held to the oracle: the label and panel
/// need a moment to follow.
const SETTLE_TICKS: u32 = 8;

/// What the run knows about its sessions. It speaks only on a screen of `SIZE`, the one on
/// which the rules know where the top bar and the panel are: a larger window centres the
/// picture and a smaller one shows only a notice.
pub(crate) struct Oracle {
    /// Set by a step the oracle does not follow; permanent.
    lost: bool,
    /// The state of each slot's session, when it has started.
    slots: [Option<State>; SLOTS],
    /// Ticks since a step that changed the answer.
    quiet: u32,
    /// The screen's size.
    size: (u16, u16),
}

impl Oracle {
    /// An oracle for a run on a screen of `size` with no session.
    pub(crate) fn new(size: (u16, u16)) -> Oracle {
        Oracle {
            lost: false,
            slots: [None; SLOTS],
            quiet: SETTLE_TICKS,
            size,
        }
    }

    /// Notes a step about to be carried out.
    pub(crate) fn step(&mut self, step: &Step) {
        match *step {
            Step::Start { slot, name }
                if usize::from(slot) < SLOTS
                    && usize::from(name) == usize::from(slot)
                    && self.slots[usize::from(slot)].is_none() =>
            {
                self.slots[usize::from(slot)] = Some(State::Idle);
                self.quiet = 0;
            }
            Step::Hook { slot, ev } if self.started(slot) => self.hook(slot, ev),
            Step::Wait(_) | Step::Focus(_) => {}
            Step::Resize(cols, rows) => {
                self.size = (cols, rows);
                self.quiet = 0;
            }
            _ => self.lost = true,
        }
    }

    /// Whether the oracle follows a session in `slot`.
    fn started(&self, slot: u8) -> bool {
        self.slots
            .get(usize::from(slot))
            .is_some_and(Option::is_some)
    }

    /// The effect of `ev` on the session in `slot`.
    fn hook(&mut self, slot: u8, ev: Ev) {
        let now = self.slots[usize::from(slot)];
        let next = match (ev, now) {
            (Ev::Prompt, Some(State::Idle)) | (Ev::Resolve, Some(State::Blocked)) => State::Working,
            (Ev::Permission | Ev::Question | Ev::Plan, Some(State::Working)) => State::Blocked,
            _ => {
                self.lost = true;
                return;
            }
        };
        self.slots[usize::from(slot)] = Some(next);
        self.quiet = 0;
    }

    /// One tick has passed.
    pub(crate) fn tick(&mut self) {
        self.quiet = self.quiet.saturating_add(1);
    }

    /// The sessions as the model must have them, once the screen has had time to follow;
    /// `None` when the run cannot say.
    pub(crate) fn known(&self) -> Option<Vec<Known>> {
        let fits = self.size == SIZE;
        if self.lost || self.quiet < SETTLE_TICKS || !fits {
            return None;
        }
        let live: Vec<(usize, State)> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.map(|s| (i, s)))
            .collect();
        if live.is_empty() {
            return None;
        }
        let alone = live.len() == 1;
        Some(
            live.into_iter()
                .map(|(i, state)| Known {
                    name: NAMES[i].to_string(),
                    state,
                    selected: alone,
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(slot: u8) -> Step {
        Step::Start { slot, name: slot }
    }

    fn hook(slot: u8, ev: Ev) -> Step {
        Step::Hook { slot, ev }
    }

    fn after(oracle: &mut Oracle, steps: &[Step]) -> Option<Vec<(String, State, bool)>> {
        for s in steps {
            oracle.step(s);
        }
        for _ in 0..SETTLE_TICKS {
            oracle.tick();
        }
        oracle.known().map(|k| {
            k.into_iter()
                .map(|k| (k.name, k.state, k.selected))
                .collect()
        })
    }

    #[test]
    fn follows_a_session_through_a_block_and_its_answer() {
        let mut o = Oracle::new((136, 40));
        let got = after(
            &mut o,
            &[start(0), hook(0, Ev::Prompt), hook(0, Ev::Question)],
        );
        assert_eq!(got, Some(vec![("harbour".into(), State::Blocked, true)]));
        let got = after(&mut o, &[hook(0, Ev::Resolve)]);
        assert_eq!(got, Some(vec![("harbour".into(), State::Working, true)]));
    }

    #[test]
    fn only_a_lone_session_is_selected() {
        let mut o = Oracle::new((136, 40));
        let steps = [start(0), start(2), hook(2, Ev::Prompt), hook(2, Ev::Plan)];
        let got = after(&mut o, &steps).unwrap();
        assert_eq!(
            got,
            [
                ("harbour".into(), State::Idle, false),
                ("lantern".into(), State::Blocked, false)
            ]
        );
    }

    #[test]
    fn says_nothing_until_the_screen_has_had_time_to_follow() {
        let mut o = Oracle::new((136, 40));
        o.step(&start(0));
        for _ in 0..SETTLE_TICKS - 1 {
            o.tick();
        }
        assert!(o.known().is_none());
        o.tick();
        assert!(o.known().is_some());
    }

    #[test]
    fn says_nothing_on_a_screen_of_any_other_size() {
        let mut o = Oracle::new((135, 40));
        assert_eq!(after(&mut o, &[start(0)]), None);
        assert!(after(&mut o, &[Step::Resize(136, 40)]).is_some());
        assert_eq!(after(&mut o, &[Step::Resize(136, 39)]), None);
        assert_eq!(after(&mut o, &[Step::Resize(137, 40)]), None);
    }

    #[test]
    fn a_step_it_does_not_follow_ends_its_say_for_good() {
        for lost in [
            Step::Press(ccworld_term::Key::Tab),
            hook(0, Ev::Stop),
            Step::Jump(5),
            Step::Start { slot: 0, name: 4 },
            Step::Start { slot: 3, name: 3 },
        ] {
            let mut o = Oracle::new((136, 40));
            assert!(after(&mut o, &[start(0), start(1)]).is_some());
            assert_eq!(after(&mut o, std::slice::from_ref(&lost)), None, "{lost:?}");
            assert_eq!(after(&mut o, &[Step::Wait(1_000)]), None);
        }
    }

    #[test]
    fn an_event_for_a_session_never_started_is_not_followed() {
        let mut o = Oracle::new((136, 40));
        assert_eq!(after(&mut o, &[hook(1, Ev::Prompt)]), None);
    }

    #[test]
    fn a_hook_the_state_cannot_take_is_not_followed() {
        for steps in [
            vec![start(1), hook(1, Ev::Resolve)],
            vec![start(1), hook(1, Ev::Question)],
            vec![start(1), hook(1, Ev::Prompt), hook(1, Ev::Prompt)],
            vec![
                start(1),
                hook(1, Ev::Prompt),
                hook(1, Ev::Plan),
                hook(1, Ev::Prompt),
            ],
        ] {
            let mut o = Oracle::new((136, 40));
            assert_eq!(after(&mut o, &steps), None, "{steps:?}");
        }
    }

    #[test]
    fn with_no_session_there_is_nothing_to_say() {
        let mut o = Oracle::new((136, 40));
        assert_eq!(after(&mut o, &[Step::Wait(1_000)]), None);
    }
}
