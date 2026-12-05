//! What a row of the generator's table draws from, and the helpers that draw the numbers and
//! names every kind of step shares: slots, names, waits, clock jumps and window sizes, each
//! from the swarm's theme and half the time at an edge the app changes behaviour at.
//!
//! Must not know: how a step is carried out, or what the rules say.

use ccworld::world::rng::Rng;

use super::corpus::{
    CJK_NAMES, HOSTILE_NAMES, NAMES, PLAIN_NAMES, SIZE_EDGES, jump_edges, wait_edges,
};
use super::r#gen::Ctx;
use super::swarm::{Clock, Config, Names, Sizes};
use super::{Profile, SIZE, pick};

/// The widest window the generator makes, past the picture's width so that it is centred.
pub(super) const WIDEST: u16 = 200;

/// What a row's function draws from.
pub(super) struct Draw<'a> {
    /// The seeded stream.
    pub(super) r: &'a mut Rng,
    /// The run so far.
    pub(super) ctx: &'a Ctx,
    /// The swarm.
    pub(super) cfg: &'a Config,
    /// The size of the run.
    pub(super) p: Profile,
}

impl Draw<'_> {
    /// The slot a step is about. A start mostly takes one of the three the oracle follows; any
    /// other step mostly goes to a session that has started, so that it is answered.
    pub(super) fn slot(&mut self, starting: bool) -> u8 {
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
    pub(super) fn name(&mut self, slot: u8) -> u8 {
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
    pub(super) fn wait(&mut self) -> u32 {
        let cap = 200 + self.p.wait;
        let edges: Vec<u32> = wait_edges().into_iter().filter(|w| *w < cap).collect();
        if !edges.is_empty() && self.r.below(2) == 0 {
            edges[pick(self.r, edges.len())]
        } else {
            200 + self.r.below(self.p.wait)
        }
    }

    /// A clock jump, in seconds: half the time one that lands on a threshold.
    pub(super) fn jump(&mut self) -> i32 {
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
    pub(super) fn size(&mut self) -> (u16, u16) {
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
pub(super) fn span(r: &mut Rng, lo: u16, hi: u16) -> u16 {
    u16::try_from(r.range(i32::from(lo), i32::from(hi))).unwrap_or(lo)
}
