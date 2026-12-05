//! Draws a run from a seed. Every kind of step is one row of a table; a case draws a swarm
//! config (which kinds are on, how heavy each is, which themes names, sizes and the clock
//! take), may play a motif, and picks each step online from what it has already played, so
//! that kinds not yet tried in the current situation come first. The steps are recorded as
//! they are chosen: replay and shrink use the list, never the generator.
//!
//! Must not know: how a step is carried out, or what the rules say.

use ccworld::world::rng::Rng;
use ccworld_term::Key;

use super::corpus::{
    CJK_NAMES, HOSTILE_NAMES, NAMES, PLAIN_NAMES, SIZE_EDGES, any_event, any_key, any_line,
    jump_edges, wait_edges,
};
use super::motif::{self, Motif};
use super::swarm::{Clock, Config, Names, Sizes};
use super::{DirMode, Ev, FINAL_WAIT, FileKind, Profile, SIZE, Step, pick};

/// The widest window the generator makes, past the picture's width so that it is centred.
const WIDEST: u16 = 200;

/// The kinds of step, in the order of the rows of `ROWS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `Step::Start`.
    Start,
    /// `Step::Hook`.
    Hook,
    /// `Step::File`.
    File,
    /// `Step::Transcript`.
    Transcript,
    /// `Step::Gone`.
    Gone,
    /// `Step::Tear`.
    Tear,
    /// `Step::Wait`.
    Wait,
    /// `Step::Jump`.
    Jump,
    /// `Step::Press`.
    Press,
    /// `Step::Focus`.
    Focus,
    /// `Step::Resize`.
    Resize,
    /// `Step::Hooks`.
    Hooks,
    /// `Step::Dir`.
    Dir,
}

/// How many kinds of step there are.
pub(crate) const KINDS: usize = 13;

impl Kind {
    /// The kind of `step`.
    pub(crate) fn of(step: &Step) -> Kind {
        match step {
            Step::Start { .. } => Kind::Start,
            Step::Hook { .. } => Kind::Hook,
            Step::File { .. } => Kind::File,
            Step::Transcript { .. } => Kind::Transcript,
            Step::Gone { .. } => Kind::Gone,
            Step::Tear { .. } => Kind::Tear,
            Step::Wait(_) => Kind::Wait,
            Step::Jump(_) => Kind::Jump,
            Step::Press(_) => Kind::Press,
            Step::Focus(_) => Kind::Focus,
            Step::Resize(..) => Kind::Resize,
            Step::Hooks(_) => Kind::Hooks,
            Step::Dir(_) => Kind::Dir,
        }
    }
}

/// What the generator has seen of the run so far.
#[derive(Clone, Debug)]
pub(crate) struct Ctx {
    /// Which slots have had a session started.
    pub(super) started: Vec<bool>,
    /// How often each kind was played, by situation (sessions started, at most three).
    pub(super) tried: [[u32; KINDS]; 4],
}

impl Ctx {
    /// A run of `slots` slots, none started.
    pub(crate) fn new(slots: usize) -> Ctx {
        Ctx {
            started: vec![false; slots],
            tried: [[0; KINDS]; 4],
        }
    }

    /// Notes that `step` was played.
    pub(crate) fn record(&mut self, step: &Step) {
        let at = self.situation();
        self.tried[at][Kind::of(step) as usize] += 1;
        if let Step::Start { slot, .. } = step
            && let Some(s) = self.started.get_mut(usize::from(*slot))
        {
            *s = true;
        }
    }

    /// How many kinds of situation to tell apart: none started, one, two, three or more.
    fn situation(&self) -> usize {
        self.started.iter().filter(|s| **s).count().min(3)
    }
}

/// What a row's function draws from.
struct Draw<'a> {
    /// The seeded stream.
    r: &'a mut Rng,
    /// The run so far.
    ctx: &'a Ctx,
    /// The swarm.
    cfg: &'a Config,
    /// The size of the run.
    p: Profile,
}

/// One kind of step: its base weight and how to draw one.
struct Row {
    /// Which kind the row draws.
    kind: Kind,
    /// Its weight before the swarm scales it.
    weight: u32,
    /// Draws a step of the kind.
    make: fn(&mut Draw) -> Step,
}

/// The kinds of step, in the order of `Kind`.
static ROWS: [Row; KINDS] = [
    Row {
        kind: Kind::Start,
        weight: 12,
        make: |d| {
            let slot = d.slot(true);
            let name = d.name(slot);
            Step::Start { slot, name }
        },
    },
    Row {
        kind: Kind::Hook,
        weight: 22,
        make: |d| {
            let slot = d.slot(false);
            let seed = d.r.next_u64();
            Step::Hook {
                slot,
                ev: any_event(d.r, seed),
            }
        },
    },
    Row {
        kind: Kind::File,
        weight: 7,
        make: |d| {
            let slot = d.slot(false);
            let seed = d.r.next_u64();
            let kind = [
                FileKind::Busy,
                FileKind::Idle,
                FileKind::Torn(seed),
                FileKind::Garbage(seed),
            ][pick(d.r, 4)];
            Step::File { slot, kind }
        },
    },
    Row {
        kind: Kind::Transcript,
        weight: 10,
        make: |d| {
            let slot = d.slot(false);
            let seed = d.r.next_u64();
            Step::Transcript {
                slot,
                line: any_line(d.r, seed, d.p.huge),
            }
        },
    },
    Row {
        kind: Kind::Gone,
        weight: 5,
        make: |d| Step::Gone {
            slot: d.slot(false),
            crash: d.r.below(2) == 0,
        },
    },
    Row {
        kind: Kind::Tear,
        weight: 2,
        make: |d| Step::Tear {
            slot: d.slot(false),
        },
    },
    Row {
        kind: Kind::Wait,
        weight: 14,
        make: |d| Step::Wait(d.wait()),
    },
    Row {
        kind: Kind::Jump,
        weight: 4,
        make: |d| Step::Jump(d.jump()),
    },
    Row {
        kind: Kind::Press,
        weight: 13,
        make: |d| Step::Press(any_key(d.r)),
    },
    Row {
        kind: Kind::Focus,
        weight: 3,
        make: |d| Step::Focus(d.r.below(2) == 0),
    },
    Row {
        kind: Kind::Resize,
        weight: 4,
        make: |d| {
            let (cols, rows) = d.size();
            Step::Resize(cols, rows)
        },
    },
    Row {
        kind: Kind::Hooks,
        weight: 2,
        make: |d| Step::Hooks(d.r.below(2) == 0),
    },
    Row {
        kind: Kind::Dir,
        weight: 2,
        make: |d| Step::Dir([DirMode::Normal, DirMode::ReadOnly, DirMode::IsFile][pick(d.r, 3)]),
    },
];

impl Draw<'_> {
    /// The slot a step is about. A start mostly takes one of the three the oracle follows; any
    /// other step mostly goes to a session that has started, so that it is answered.
    fn slot(&mut self, starting: bool) -> u8 {
        let started = &self.ctx.started;
        let live: Vec<usize> = (0..started.len()).filter(|&i| started[i]).collect();
        let at = if starting && self.r.below(4) != 0 {
            pick(self.r, started.len().min(3))
        } else if !starting && !live.is_empty() && self.r.below(4) != 0 {
            live[pick(self.r, live.len())]
        } else {
            pick(self.r, started.len())
        };
        u8::try_from(at).unwrap_or(0)
    }

    /// The name of a session started in `slot`, from the swarm's theme.
    fn name(&mut self, slot: u8) -> u8 {
        let from = |r: &mut Rng, list: &[u8]| list[pick(r, list.len())];
        match self.cfg.names {
            Names::Plain if slot < 3 => slot,
            Names::Plain => from(self.r, &PLAIN_NAMES),
            Names::Cjk => from(self.r, &CJK_NAMES),
            Names::Hostile => from(self.r, &HOSTILE_NAMES),
            Names::Mixed if slot < 3 && self.r.below(4) != 0 => slot,
            Names::Mixed => u8::try_from(pick(self.r, NAMES.len())).unwrap_or(0),
        }
    }

    /// A wait, in milliseconds: half the time an edge of the app's timers that fits the
    /// profile, otherwise anything up to the profile's longest.
    fn wait(&mut self) -> u32 {
        let cap = 200 + self.p.wait;
        let edges: Vec<u32> = wait_edges().into_iter().filter(|w| *w < cap).collect();
        if !edges.is_empty() && self.r.below(2) == 0 {
            edges[pick(self.r, edges.len())]
        } else {
            200 + self.r.below(self.p.wait)
        }
    }

    /// A clock jump, in seconds: half the time one that lands on a threshold.
    fn jump(&mut self) -> i32 {
        let steady = self.cfg.clock == Clock::Steady;
        if self.r.below(2) == 0 {
            let edges: Vec<i32> = jump_edges()
                .into_iter()
                .filter(|s| !steady || s.abs() <= 61)
                .collect();
            edges[pick(self.r, edges.len())]
        } else if steady {
            self.r.range(-60, 61)
        } else {
            self.r.range(-7_200, 86_400 * 3)
        }
    }

    /// A window size from the swarm's theme; half the time an edge where the picture changes.
    fn size(&mut self) -> (u16, u16) {
        let r = &mut *self.r;
        if self.cfg.sizes == Sizes::Fixed {
            return SIZE;
        }
        if self.cfg.sizes == Sizes::Boundary || r.below(2) == 0 {
            return SIZE_EDGES[pick(r, SIZE_EDGES.len())];
        }
        match self.cfg.sizes {
            Sizes::Odd => (SIZE.0 + 1 + 2 * span(r, 0, 32), span(r, SIZE.1, 70)),
            Sizes::Fine => (span(r, 240, 300), span(r, 70, 90)),
            _ if r.below(2) == 0 => (span(r, SIZE.0, WIDEST), span(r, SIZE.1, 70)),
            _ => (span(r, 10, SIZE.0 + 1), span(r, 5, 70)),
        }
    }
}

/// A number in `[lo, hi)` that fits a terminal's size.
fn span(r: &mut Rng, lo: u16, hi: u16) -> u16 {
    u16::try_from(r.range(i32::from(lo), i32::from(hi))).unwrap_or(lo)
}

/// The online part: draws the steps of a case one at a time.
pub(crate) struct Generator {
    /// The seeded stream.
    r: Rng,
    /// The case's swarm.
    cfg: Config,
    /// The size of the run.
    p: Profile,
}

impl Generator {
    /// A generator that goes on with `r` (it draws the swarm from it first).
    pub(crate) fn new(mut r: Rng, p: Profile) -> Generator {
        let cfg = Config::draw(&mut r);
        Generator { r, cfg, p }
    }

    /// Plays the case under `cfg` in place of the swarm it drew.
    #[cfg(test)]
    pub(crate) fn set_config(&mut self, cfg: Config) {
        self.cfg = cfg;
    }

    /// The next step, given what has been played. Before any session has started it is a
    /// start; then kinds are drawn by weight, and the ones not yet tried in the current
    /// situation weigh double.
    pub(crate) fn next(&mut self, ctx: &Ctx) -> Step {
        let row = if ctx.situation() == 0 {
            &ROWS[Kind::Start as usize]
        } else {
            self.row(ctx)
        };
        (row.make)(&mut Draw {
            r: &mut self.r,
            ctx,
            cfg: &self.cfg,
            p: self.p,
        })
    }

    /// A row drawn by the swarm's weights.
    fn row(&mut self, ctx: &Ctx) -> &'static Row {
        let at = ctx.situation();
        let weights: Vec<u32> = ROWS
            .iter()
            .map(|row| {
                let w = self.cfg.weight(row.kind, row.weight);
                if ctx.tried[at][row.kind as usize] == 0 {
                    w * 2
                } else {
                    w
                }
            })
            .collect();
        let mut left = self.r.below(weights.iter().sum::<u32>().max(1));
        for (row, w) in ROWS.iter().zip(weights) {
            if left < w {
                return row;
            }
            left -= w;
        }
        &ROWS[Kind::Wait as usize]
    }
}

/// Whether a run drawn from `seed` is a tame one, whose every state the rules can check.
pub(crate) fn is_tame(seed: u64) -> bool {
    Rng::new(seed).below(4) == 0
}

/// The run `seed` stands for, the same on every machine. A wild run opens as a tame one does,
/// for a third of its steps and a stretch of waiting, so that the screen is held to what the
/// run knows before the damage starts.
pub(crate) fn generate(seed: u64, p: Profile) -> Vec<Step> {
    drawn(seed, p).0
}

/// [`generate`], and the motif the run plays, if any.
pub(crate) fn drawn(seed: u64, p: Profile) -> (Vec<Step>, Option<Motif>) {
    let mut r = Rng::new(seed);
    let tame = r.below(4) == 0;
    let slots = if tame {
        3
    } else {
        [2, 4, 16, 40][pick(&mut r, 4)]
    };
    let count = 4 + r.below(p.steps.saturating_sub(3));
    let opening = if tame { count } else { count / 3 };
    let plain = slots.min(3);
    let mut states = vec![0; plain];
    let mut steps = Vec::new();
    for _ in 0..opening {
        let slot = u8::try_from(pick(&mut r, plain)).unwrap_or(0);
        steps.push(tame_step(&mut r, slot, &mut states, p));
    }
    let mut ctx = Ctx::new(slots);
    for s in &steps {
        ctx.record(s);
    }
    if opening > 0 && !tame {
        steps.push(Step::Wait(FINAL_WAIT + r.below(p.wait)));
    }
    let mut g = Generator::new(r, p);
    let room = usize::try_from(count - opening).unwrap_or(0);
    let mut motif = motif::plan(&mut g.r, room);
    let mut played = 0;
    let mut played_motif = None;
    while played < room {
        let mut batch = vec![];
        if let Some((_, m)) = motif.filter(|(at, _)| *at == played) {
            motif = None;
            batch = expand_within(m, &mut g.r, room - played);
            played_motif = (!batch.is_empty()).then_some(m);
        }
        if batch.is_empty() {
            batch.push(g.next(&ctx));
        }
        played += batch.len();
        for s in batch {
            ctx.record(&s);
            steps.push(s);
        }
    }
    // The last state of the run gets time to show and to be judged.
    steps.push(Step::Wait(FINAL_WAIT + g.r.below(p.wait)));
    (steps, played_motif)
}

/// The steps of `motif`, or none when they do not fit in `room` steps.
fn expand_within(motif: Motif, r: &mut Rng, room: usize) -> Vec<Step> {
    let steps = motif.expand(r);
    if steps.len() <= room { steps } else { vec![] }
}

/// A step the oracle can follow: sessions start, are prompted, wait on the person, go on and
/// end their turns. `states` holds each slot's: 0 not started, 1 idle, 2 working, 3 blocked,
/// 4 turn ended.
fn tame_step(r: &mut Rng, slot: u8, states: &mut [u8], p: Profile) -> Step {
    let state = &mut states[usize::from(slot)];
    let ev = |ev| Step::Hook { slot, ev };
    let (hook, next) = match *state {
        0 => {
            *state = 1;
            return Step::Start { slot, name: slot };
        }
        1 | 4 => (Ev::Prompt, 2),
        2 => match pick(r, 6) {
            0 => (Ev::Permission, 3),
            1 => (Ev::Question, 3),
            2 => (Ev::Plan, 3),
            3 => (Ev::Stop, 4),
            4 => (Ev::Fail, 4),
            _ => (Ev::IdleNote, 4),
        },
        _ if r.below(4) == 0 => (Ev::Stop, 4),
        _ => (Ev::Resolve, 2),
    };
    match r.below(6) {
        0 | 1 => {
            *state = next;
            ev(hook)
        }
        2 if r.below(2) == 0 => Step::Press([Key::Tab, Key::Up, Key::Left][pick(r, 3)]),
        2 => Step::Focus(r.below(2) == 0),
        3 if r.below(2) == 0 => Step::Resize(SIZE.0, SIZE.1),
        3 => Step::Resize(span(r, SIZE.0, WIDEST), span(r, SIZE.1, SIZE.1 + 30)),
        _ => Step::Wait(2_000 + r.below(p.wait)),
    }
}
