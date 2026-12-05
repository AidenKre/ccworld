//! Motifs: short scripts of the shape that broke the app before, drawn now and then and
//! expanded at once into plain steps, so that the shrinker cuts them like any others.
//!
//! Must not know: how a step is carried out, or which rule the shape is meant to break.

use ccworld::world::rng::Rng;
use ccworld_term::Key;

use super::corpus::{SIZE_EDGES, WIDE_NAME};
use super::{Ev, FINAL_WAIT, SIZE, Step, pick};

/// A shape worth playing on purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Motif {
    /// A dialog is open while a hook event, a resize and a wait go by.
    Overlay,
    /// A wide name in a window of odd margin that is then blocked.
    WideName,
    /// Two sessions start together and the second asks for permission.
    Twin,
    /// A rename is typed, then its session ends.
    RenameGone,
    /// A session blocks, the clock goes back, and the answer is stamped before the block.
    JumpBack,
    /// Nine to thirteen sessions, all blocked.
    Crowd,
}

/// Every motif.
pub(crate) const MOTIFS: [Motif; 6] = [
    Motif::Overlay,
    Motif::WideName,
    Motif::Twin,
    Motif::RenameGone,
    Motif::JumpBack,
    Motif::Crowd,
];

/// The share of runs, in percent, that play one motif.
pub(crate) const SHARE: u32 = 15;

/// The motif a run plays and the step at which it starts, when it plays one in a stretch of
/// `room` steps.
pub(crate) fn plan(r: &mut Rng, room: usize) -> Option<(usize, Motif)> {
    let wanted = r.below(100) < SHARE;
    let at = pick(r, room.max(1));
    let motif = MOTIFS[pick(r, MOTIFS.len())];
    (wanted && room > 0).then_some((at, motif))
}

impl Motif {
    /// The plain steps of the motif. Each starts the sessions it names, so that it reads the
    /// same wherever in a run it falls.
    pub(crate) fn expand(self, r: &mut Rng) -> Vec<Step> {
        let hook = |slot, ev| Step::Hook { slot, ev };
        let start = |slot: u8| Step::Start { slot, name: slot };
        match self {
            Motif::Overlay => {
                let slot = u8::try_from(pick(r, 3)).unwrap_or(0);
                let key = if r.below(2) == 0 { 's' } else { 'r' };
                let ev = [Ev::Permission, Ev::Stop, Ev::End, Ev::Prompt][pick(r, 4)];
                let (cols, rows) = SIZE_EDGES[pick(r, SIZE_EDGES.len())];
                vec![
                    start(slot),
                    Step::Press(Key::Char(key)),
                    hook(slot, ev),
                    Step::Resize(cols, rows),
                    Step::Wait(1_000 + r.below(3_000)),
                ]
            }
            Motif::WideName => {
                // An odd number of spare columns cannot be split evenly between the sides.
                let cols = SIZE.0 + 1 + 2 * u16::try_from(r.below(30)).unwrap_or(0);
                vec![
                    Step::Start {
                        slot: 0,
                        name: WIDE_NAME,
                    },
                    Step::Resize(cols, SIZE.1 + u16::try_from(r.below(20)).unwrap_or(0)),
                    Step::Press(Key::Char('s')),
                    hook(0, Ev::Permission),
                    Step::Wait(2_000),
                ]
            }
            Motif::Twin => vec![
                start(0),
                start(1),
                hook(0, Ev::Prompt),
                hook(1, Ev::Prompt),
                hook(1, Ev::Permission),
                Step::Wait(3_000),
            ],
            Motif::RenameGone => vec![
                start(0),
                Step::Press(Key::Char('r')),
                Step::Press(Key::Char('x')),
                Step::Gone {
                    slot: 0,
                    crash: false,
                },
                Step::Wait(FINAL_WAIT + 2_000),
            ],
            Motif::JumpBack => vec![
                start(0),
                hook(0, Ev::Prompt),
                hook(0, Ev::Permission),
                Step::Wait(1_000),
                Step::Jump(-r.range(1, 3_600)),
                hook(0, Ev::Resolve),
                Step::Wait(2_000),
            ],
            Motif::Crowd => {
                let n = u8::try_from(9 + r.below(5)).unwrap_or(9);
                let mut steps: Vec<Step> = (0..n).map(start).collect();
                steps.extend((0..n).map(|slot| hook(slot, Ev::Permission)));
                steps.push(Step::Wait(3_000));
                steps
            }
        }
    }
}
