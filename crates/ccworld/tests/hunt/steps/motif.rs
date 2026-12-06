//! Motifs: short scripts of the shape that broke the app before, drawn now and then and
//! expanded at once into plain steps, so that the shrinker cuts them like any others.
//!
//! Must not know: how a step is carried out, or which rule the shape is meant to break.

use ccworld::world::rng::Rng;
use ccworld_term::Key;

use super::corpus::{SIZE_EDGES, WIDE_NAME};
use super::{Ev, FINAL_WAIT, Line, SIZE, Step, pick};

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
    /// Thirteen sessions start together, nine or more of them are given the same
    /// state, and some end together.
    Crowd,
    /// One session is walked through the states the spec lets it move between, plan limit
    /// included.
    Walk,
}

/// Every motif.
pub(crate) const MOTIFS: [Motif; 7] = [
    Motif::Overlay,
    Motif::WideName,
    Motif::Twin,
    Motif::RenameGone,
    Motif::JumpBack,
    Motif::Crowd,
    Motif::Walk,
];

/// The share of runs, in percent, that play one motif.
pub(crate) const SHARE: u32 = 15;

/// The motif a run plays and the step at which it starts, when it plays one in a stretch of
/// `room` steps.
pub(crate) fn plan(r: &mut Rng, room: usize) -> Option<(usize, Motif)> {
    let wanted = r.below(100) < SHARE;
    let at = pick(r, room.max(1));
    // The walk covers the most transitions, so it is drawn half of the time.
    let motif = if r.below(2) == 0 {
        Motif::Walk
    } else {
        MOTIFS[pick(r, MOTIFS.len())]
    };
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
                let n = 13;
                let mut steps: Vec<Step> = (0..n).map(start).collect();
                // More than eight blocked fill the pier, more than twelve working fill the
                // fishing grounds, and the thirteenth ship is more than the sea holds (R31, R35).
                let (ev, skipped) =
                    [(Ev::Permission, 0), (Ev::Prompt, 0), (Ev::Stop, 4)][pick(r, 3)];
                steps.extend((skipped..n).map(|slot| hook(slot, ev)));
                let gone = u8::try_from(2 + r.below(2)).unwrap_or(2);
                steps.extend((0..gone).map(|slot| Step::Gone { slot, crash: false }));
                steps.push(Step::Wait(3_000));
                steps
            }
            Motif::Walk => walk(r),
        }
    }
}

/// Where the walk's session is, as the spec's table (R12, R14) has it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    Idle,
    Working,
    /// Waiting on the person; true when a plan limit holds the session behind the prompt.
    Blocked(bool),
    Done,
    Error,
    Limit,
}

/// How long a run waits, in seconds, to be sure the plan limit has lifted.
const PAST_RESET: i32 = 3_700;

/// The ways out of `at` that the spec answers plainly, each as the steps it takes and the state
/// it leads to; `lifted` once the clock has passed the plan's reset. A plan limit holds a session
/// until its reset (R14): a stop, a failure or a restart leave it limited, a prompt begins a turn
/// that ends the hold, and a prompt open on the person is cleared only by evidence that it
/// resolved (R12), so a limit line waits behind it. A limit line is given time to be read before
/// the next event.
fn moves(at: At, lifted: bool, slot: u8, r: &mut Rng) -> Vec<(Vec<Step>, At)> {
    let wait = 200 + r.below(1_200);
    let hook = |ev| vec![Step::Hook { slot, ev }, Step::Wait(wait)];
    let line = |line| vec![Step::Transcript { slot, line }, Step::Wait(2_500)];
    let (prompt, ask, stop) = (hook(Ev::Prompt), hook(Ev::Permission), hook(Ev::Stop));
    let (fail, error) = (hook(Ev::Fail), line(Line::Error));
    let limit = (!lifted).then(|| line(Line::Limit));
    // The moves that bring a plan limit down on a session that is not blocked.
    let hit = limit.clone().map(|l| (l, At::Limit));
    let mut out = match at {
        At::Idle => vec![
            (prompt, At::Working),
            (ask, At::Blocked(false)),
            (stop, At::Done),
            (fail, At::Error),
            (error, At::Error),
        ],
        At::Working => vec![
            (ask, At::Blocked(false)),
            (stop, At::Done),
            (fail, At::Error),
            (error, At::Error),
        ],
        At::Blocked(held) => {
            let after = |plain| if held { At::Limit } else { plain };
            let mut out = vec![
                (hook(Ev::Resolve), after(At::Working)),
                (stop, after(At::Done)),
                (prompt, At::Working),
            ];
            // A failure notifies an error that a limited session never shows (hunt-bug-7).
            out.extend((!held).then_some((fail, At::Error)));
            out.extend(limit.map(|l| (l, At::Blocked(true))));
            out
        }
        At::Done => vec![
            (prompt, At::Working),
            (ask, At::Blocked(false)),
            (fail, At::Error),
            (error, At::Error),
        ],
        At::Error => vec![
            (prompt, At::Working),
            (stop, At::Done),
            (ask, At::Blocked(false)),
        ],
        At::Limit => {
            // The moves that leave the limit are listed twice, so the walk leaves it more often
            // than it stays; a failure is left out, since it notifies an error the screen never
            // shows (hunt-bug-7).
            let leave = [
                (prompt, At::Working),
                (ask, At::Blocked(true)),
                (error, At::Error),
            ];
            let mut out = vec![(stop, At::Limit), (hook(Ev::Resume), At::Limit)];
            out.extend(leave.iter().cloned());
            out.extend(leave);
            if !lifted {
                out.push((vec![Step::Jump(PAST_RESET), Step::Wait(1_000)], At::Idle));
            }
            out
        }
    };
    if !matches!(at, At::Blocked(_) | At::Limit) {
        out.extend(hit);
    }
    out
}

/// A session started and walked eight to twelve times between states, each move drawn from those
/// the state allows.
fn walk(r: &mut Rng) -> Vec<Step> {
    let slot = u8::try_from(pick(r, 3)).unwrap_or(0);
    let mut steps = vec![Step::Start { slot, name: slot }];
    let (mut at, mut lifted) = (At::Idle, false);
    for _ in 0..8 + pick(r, 5) {
        let mut options = moves(at, lifted, slot, r);
        let chosen = pick(r, options.len());
        let (played, to) = options.swap_remove(chosen);
        lifted |= played.iter().any(|s| matches!(s, Step::Jump(_)));
        steps.extend(played);
        at = to;
    }
    steps
}
