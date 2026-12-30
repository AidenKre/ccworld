//! The frost fair: striped tents on the full sea ice while a limit is in force, one for each
//! half hour that is left of it, and a few skaters between them who come and go. The tents
//! are painted into the scene; a skater is a picture to lay over the cells, as an owl is.
//! What shows follows from the clock alone, so a fair begun by one run goes on in the next.
//!
//! Must not know: sessions, files, cells, what the limit measures.

mod ground;
mod sprite;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use ccworld_term::Picture;

use super::canvas::Canvas;
use super::cutout::cutout;
use super::dory::Water;
use super::extent::Rect;
use super::fleet_draw::Piece;
use super::geo::View;
use ground::{Ground, Way};
use sprite::Look;

pub use ground::{Spot, Tent};

/// The most tents that stand.
pub const MAX_TENTS: usize = 8;
/// The most skaters there are.
pub const MAX_SKATERS: usize = 6;
/// How long a limit is in force before the fair opens.
pub const OPENS_MS: u64 = 600_000;
/// How long before the end of the limit the last tent comes down: the ice must bear nothing
/// when it breaks up.
pub const CLOSES_MS: u64 = 60_000;
/// What one tent stands for.
pub const TENT_MS: u64 = 1_800_000;
/// The skaters come out this often.
pub const COME_MS: u64 = 600_000;
/// How long they stay: a fifth of the time, so that a fair of days is mostly still.
pub const STAY_MS: u64 = 120_000;
/// How long a skater takes for a step of one pixel.
pub const STEP_MS: u64 = 200;
/// The first half of the key of every piece: no ship, dory, rack, owl or man on shore has it.
pub const KEY: u64 = u64::MAX - 2;

/// Steps between one skater coming out of the tent and the next.
const APART: usize = 15;
/// Steps of one stroke.
const STROKE: usize = 5;
/// How many steps ahead a skater looks for the side to face.
const AHEAD: usize = 6;
/// Room round a skater's feet, more than either look reaches.
const AROUND: i32 = 8;

/// How far a fair has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Season {
    /// How long it has been open, in milliseconds.
    pub open_ms: u64,
    /// How long until the last tent comes down, in milliseconds; never 0.
    pub left_ms: u64,
}

impl Season {
    /// The fair at `now_ms` of a limit hit at `hit_ms` that ends at `ends_ms`; `None` before
    /// it opens and once it has closed. Any of them may be any number: a limit that ends
    /// before its fair would open has none.
    #[must_use]
    pub fn at(hit_ms: u64, ends_ms: u64, now_ms: u64) -> Option<Season> {
        let open_ms = now_ms.checked_sub(hit_ms.saturating_add(OPENS_MS))?;
        let left_ms = ends_ms.saturating_sub(CLOSES_MS).saturating_sub(now_ms);
        (left_ms > 0).then_some(Season { open_ms, left_ms })
    }

    /// How many tents stand: one for each half hour left, a started one counted whole.
    #[must_use]
    pub fn tents(self) -> usize {
        let halves = self.left_ms.div_ceil(TENT_MS);
        usize::try_from(halves).map_or(MAX_TENTS, |n| n.min(MAX_TENTS))
    }

    /// How many skaters are at the fair: four beside a single tent, six beside three or more.
    fn skaters(self) -> usize {
        (self.tents() + 3).min(MAX_SKATERS)
    }

    /// The step of their visit the skaters are at; `None` between two visits, and through one
    /// that the end of the fair would cut short.
    fn step(self) -> Option<usize> {
        let into = self.open_ms % COME_MS;
        let stays = into < STAY_MS && self.left_ms >= STAY_MS - into;
        usize::try_from(into / STEP_MS).ok().filter(|_| stays)
    }
}

/// Paints `tents` on `c`.
pub fn paint_tents(c: &mut Canvas, tents: &[Tent]) {
    for &(at, number) in tents {
        sprite::paint_tent(c, at, number);
    }
}

/// The plot of the fair and what is kept to show it.
#[derive(Debug, Default)]
pub struct Fair {
    /// What the plot was worked out for.
    asked: Option<(View, Vec<Rect>)>,
    ground: Ground,
    /// The pictures of the looks shown so far, with where each lies from the feet.
    kept: Vec<(Look, Arc<Picture>, Spot)>,
}

impl Fair {
    /// The tents that stand at `season` in `view`: on its ice, off the land `water` says there
    /// is and off every box of `taken`. Fewer where there is no room. The plot is worked out
    /// again only when the view or a box has changed.
    pub fn tents(
        &mut self,
        view: &View,
        water: &Water,
        taken: Vec<Rect>,
        season: Season,
    ) -> &[Tent] {
        let asked = Some((*view, taken));
        if self.asked != asked {
            self.asked = asked;
            let taken = self.asked.as_ref().map_or(&[][..], |a| &a.1);
            self.ground = Ground::find(view, water, taken);
        }
        let n = season.tents().min(self.ground.tents.len());
        &self.ground.tents[..n]
    }

    /// The skaters out at `season` about the tents of the last [`Fair::tents`], the farthest
    /// first.
    pub fn skaters(&mut self, season: Season) -> Vec<Piece> {
        let Some(step) = season.step() else {
            return Vec::new();
        };
        let mut out: Vec<(Spot, Look)> = self
            .ground
            .ways
            .iter()
            .filter(|(who, _)| *who < season.skaters())
            .filter_map(|(who, way)| {
                let step = step.checked_sub(who * APART)?;
                let (at, right) = way.at(step, visit_steps() - who * APART)?;
                let stroke = step / STROKE % 2 == 1;
                Some((
                    at,
                    Look {
                        who: *who,
                        right,
                        stroke,
                    },
                ))
            })
            .collect();
        out.sort_by_key(|(at, look)| (at.1, look.who));
        let pieces = (0..).zip(out);
        pieces
            .filter_map(|(place, (at, look))| self.piece(place, at, look))
            .collect()
    }

    /// The picture of `look` with its feet at `at`, `place` skaters behind it.
    fn piece(&mut self, place: i32, at: Spot, look: Look) -> Option<Piece> {
        if !self.kept.iter().any(|k| k.0 == look) {
            let paint = |c: &mut Canvas| sprite::paint_skater(c, (AROUND, AROUND), look);
            let (picture, (x, y)) = cutout((2 * AROUND, 2 * AROUND), &paint)?;
            let from = (x - AROUND, y - AROUND);
            self.kept.push((look, Arc::new(picture), from));
        }
        let (_, picture, from) = self.kept.iter().find(|k| k.0 == look)?;
        Some(Piece {
            key: (KEY, u32::try_from(look.who).unwrap_or(0)),
            at: (at.0 + from.0, at.1 + from.1),
            picture: Arc::clone(picture),
            // Every ship's first order is 3 or more, so six skaters share the three below.
            order: (place / 2).min(2),
            foot: at.1,
        })
    }
}

/// The steps of a whole visit.
fn visit_steps() -> usize {
    usize::try_from(STAY_MS / STEP_MS).unwrap_or(0)
}

impl Way {
    /// Where the skater is at `step` of a visit of `steps`, and whether facing right: out to
    /// the round, as many whole times about it as the visit leaves time for, and home the way
    /// they came; `None` once inside.
    fn at(&self, step: usize, steps: usize) -> Option<(Spot, bool)> {
        let at = self.spot(step, steps)?;
        let turns = (step + 1..=step + AHEAD)
            .map_while(|s| self.spot(s, steps))
            .find(|p| p.0 != at.0);
        Some((at, turns.is_none_or(|p| p.0 > at.0)))
    }

    /// Where the skater is at `step` of a visit of `steps`.
    fn spot(&self, step: usize, steps: usize) -> Option<Spot> {
        let (out, lap) = (self.out.len(), self.round.len());
        let laps = steps.checked_sub(2 * out)?.checked_div(lap)?;
        if laps == 0 {
            return None;
        }
        let back = out + laps * lap;
        if step < out {
            self.out.get(step).copied()
        } else if step < back {
            self.round.get((step - out) % lap).copied()
        } else {
            let home = (step - back).checked_add(1)?;
            out.checked_sub(home).and_then(|i| self.out.get(i)).copied()
        }
    }
}
