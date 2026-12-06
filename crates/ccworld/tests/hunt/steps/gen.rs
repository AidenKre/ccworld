//! Draws a run from a seed. Every kind of step is one row of a table; a case draws a swarm
//! config (which kinds are on, how heavy each is, which themes names, sizes and the clock
//! take), may play a motif, and picks each step online from what it has already played, so
//! that kinds not yet tried in the current situation come first. The steps are recorded as
//! they are chosen: replay and shrink use the list, never the generator.
//!
//! Must not know: how a step is carried out, or what the rules say.

use ccworld::world::rng::Rng;
use ccworld_term::Key;

use super::bytes::{self, KINDS as BYTES_KINDS};
use super::corpus::{any_event, any_fault, any_key, any_line};
use super::draw::{Draw, WIDEST, span};
use super::files;
use super::motif::{self, Motif};
use super::swarm::Config;
use super::{DirMode, Ev, FINAL_WAIT, Fault, FileKind, Profile, SIZE, Step, pick};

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
    /// `Step::Bytes`.
    Bytes,
    /// `Step::Storm`.
    Storm,
    /// `Step::Fault`.
    Fault,
    /// `Step::FocusSession`.
    FocusSession,
    /// `Step::Stray`.
    Stray,
    /// `Step::Events`.
    Events,
    /// `Step::Age`.
    Age,
    /// `Step::Snapshot`.
    Snapshot,
    /// `Step::Zone`.
    Zone,
    /// `Step::Restart`.
    Restart,
    /// `Step::Clear`.
    Clear,
}

/// How many kinds of step there are.
pub(crate) const KINDS: usize = 24;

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
            Step::Bytes { .. } => Kind::Bytes,
            Step::Storm(_) => Kind::Storm,
            Step::Fault(_) => Kind::Fault,
            Step::FocusSession(_) => Kind::FocusSession,
            Step::Stray { .. } => Kind::Stray,
            Step::Events { .. } => Kind::Events,
            Step::Age { .. } => Kind::Age,
            Step::Snapshot { .. } => Kind::Snapshot,
            Step::Zone(_) => Kind::Zone,
            Step::Restart => Kind::Restart,
            Step::Clear { .. } => Kind::Clear,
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
    Row {
        kind: Kind::Bytes,
        weight: 8,
        make: |d| Step::Bytes {
            bytes: bytes::make(BYTES_KINDS[pick(d.r, BYTES_KINDS.len())], d.r),
            cut: d.r.next_u64(),
        },
    },
    Row {
        kind: Kind::Storm,
        weight: 2,
        make: |d| {
            let (a, b) = (d.size(), d.size());
            // Half the storms end where they began: the screen was blanked twice meanwhile.
            let sizes = if d.r.below(2) == 0 {
                vec![a, b, a]
            } else {
                (0..2 + d.r.below(5)).map(|_| d.size()).collect()
            };
            Step::Storm(sizes)
        },
    },
    Row {
        kind: Kind::Fault,
        weight: 3,
        make: |d| Step::Fault(any_fault(d.r)),
    },
    Row {
        kind: Kind::FocusSession,
        weight: 2,
        make: |d| Step::FocusSession(u8::try_from(d.r.below(4)).unwrap_or(0)),
    },
    Row {
        kind: Kind::Stray,
        weight: 3,
        make: files::stray,
    },
    Row {
        kind: Kind::Events,
        weight: 3,
        make: files::events,
    },
    Row {
        kind: Kind::Age,
        weight: 2,
        make: files::age,
    },
    Row {
        kind: Kind::Snapshot,
        weight: 3,
        make: files::snapshot,
    },
    Row {
        kind: Kind::Zone,
        weight: 1,
        make: files::zone,
    },
    Row {
        kind: Kind::Restart,
        weight: 1,
        make: |_| Step::Restart,
    },
    Row {
        kind: Kind::Clear,
        weight: 2,
        make: |d| Step::Clear {
            slot: d.slot(false),
        },
    },
];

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
            // A motif is played whole, so a run that plays one may be longer than its profile.
            batch = m.expand(&mut g.r);
            played_motif = Some(m);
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
    if g.cfg.text_scale {
        steps.insert(0, Step::Fault(Fault::TextScale));
    }
    // The last state of the run gets time to show and to be judged.
    steps.push(Step::Wait(FINAL_WAIT + g.r.below(p.wait)));
    (steps, played_motif)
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
