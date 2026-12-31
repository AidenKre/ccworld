//! The frost fair: striped tents in a ring round the harbour, joined by lanterns, on the full
//! sea ice while a limit is in force, one for each half hour that is left of it, and a few
//! skaters between them who come and go. The tents and the lanterns are painted into the scene; a skater is a picture to lay over the cells, as an owl is.
//! What shows follows from the clock alone, so a fair begun by one run goes on in the next.
//!
//! Must not know: sessions, files, cells, what the limit measures.

mod ground;
mod lane;
mod sprite;
#[cfg(test)]
mod tests;
mod ways;

use std::sync::Arc;

use ccworld_term::Picture;

use super::canvas::Canvas;
use super::cutout::cutout;
use super::dory::Water;
use super::extent::Rect;
use super::fleet_draw::Piece;
use super::geo::View;
use ground::Ice;
use sprite::Look;
use ways::Ways;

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
/// How long they stay: under half of the time, so that a fair of days is mostly still.
pub const STAY_MS: u64 = 240_000;
/// How long a skater takes for a step of one pixel.
pub const STEP_MS: u64 = 200;
/// The first half of the key of every piece: no ship, dory, rack, owl or man on shore has it.
pub const KEY: u64 = u64::MAX - 2;

/// Steps between one skater coming out and the next.
const APART: usize = 5;
/// Steps between two who come out of the same tent, so that they are not a bunch.
const BEHIND: usize = 60;
/// Two skaters closer than this both ways, in pixels, are hard to tell apart; closer than twice
/// as much they look like a pair.
const NEAR: i32 = 8;
/// What a step counts at which two are hard to tell apart, beside one at which they are a pair.
const HIDES: usize = 3;
/// The most that two count for who only meet, past each other or past one who halts.
const MEETS: usize = 30;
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

    /// The step of their visit the skaters are at; `None` between two visits, and through one
    /// that the end of the fair would cut short.
    fn step(self) -> Option<usize> {
        let into = self.open_ms % COME_MS;
        let stays = into < STAY_MS && self.left_ms >= STAY_MS - into;
        usize::try_from(into / STEP_MS).ok().filter(|_| stays)
    }

    /// How many tents still stand when the visit is over: the skaters go in at no other, so
    /// that none is left before one that has come down.
    fn stay_up(self) -> usize {
        let rest = STAY_MS.saturating_sub(self.open_ms % COME_MS);
        let left_ms = self.left_ms.saturating_sub(rest).max(1);
        Season { left_ms, ..self }.tents()
    }
}

/// What stands on the ice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stands {
    /// The tents, in the order they are counted: the last to stand is the first.
    pub tents: Vec<Tent>,
    /// Where the lanterns between them stand.
    pub lights: Vec<Spot>,
}

/// Paints `stands` on `c`.
pub fn paint_stands(c: &mut Canvas, stands: &Stands) {
    for &at in &stands.lights {
        sprite::paint_light(c, at);
    }
    for &(at, number) in &stands.tents {
        sprite::paint_tent(c, at, number);
    }
}

/// The way of a skater through a visit.
#[derive(Debug)]
struct Round {
    /// How many steps after the first skater this one comes out.
    late: usize,
    /// Where the skater is at each step from then on.
    spots: Vec<Spot>,
}

impl Round {
    /// How much this skater and the one of `other` go about together: the longest they are a
    /// pair without a break, and [`HIDES`] for every step they are hard to tell apart.
    fn beside(&self, other: &Round) -> usize {
        let from = self.late.max(other.late);
        let [ours, theirs] = [self, other].map(|r| r.spots.iter().skip(from - r.late));
        let (mut run, mut longest, mut hidden) = (0, 0, 0);
        for (a, b) in ours.zip(theirs) {
            let apart = (a.0 - b.0).abs().max((a.1 - b.1).abs());
            run = if apart < 2 * NEAR { run + 1 } else { 0 };
            longest = longest.max(run);
            hidden += usize::from(apart < NEAR);
        }
        longest + HIDES * hidden
    }
}

/// How many skaters come out while `stay` tents stand to the end of their visit: four beside a
/// single one, six beside three or more. They all stay, also when a tent comes down meanwhile.
fn skaters_at(stay: usize) -> usize {
    (stay + 3).min(MAX_SKATERS)
}

/// What a set of rounds is for: the tents that stand to the end of the visit, and its number.
type Visit = (usize, u64);

/// The tents of the fair, the ways between them and what is kept to show them.
#[derive(Debug, Default)]
pub struct Fair {
    /// What the tents were set out for.
    asked: Option<(View, Vec<Rect>)>,
    /// Every tent there is room for, in the order they are counted.
    tents: Vec<Tent>,
    /// The ways between them.
    ways: Ways,
    /// What stands of it.
    stands: Stands,
    /// Every skater's round of the visit it was last asked for.
    rounds: Option<(Visit, Vec<Round>)>,
    /// The pictures of the looks shown so far, with where each lies from the feet.
    kept: Vec<(Look, Arc<Picture>, Spot)>,
}

impl Fair {
    /// What stands at `season` in `view`: on its ice, off the land `water` says there is and
    /// off every box of `taken`. Fewer tents where there is no room; the lanterns stay to the
    /// end. All is set out again only when the view or a box has changed.
    pub fn stands(
        &mut self,
        view: &View,
        water: &Water,
        taken: Vec<Rect>,
        season: Season,
    ) -> &Stands {
        let asked = Some((*view, taken));
        if self.asked != asked {
            self.asked = asked;
            let taken = self.asked.as_ref().map_or(&[][..], |a| &a.1);
            let ice = Ice { water, taken };
            self.tents = ground::tents(view, ice);
            self.ways = Ways::find(ice, &self.tents);
            self.stands = Stands {
                tents: Vec::new(),
                lights: ways::lights(ice, &self.tents),
            };
            self.rounds = None;
        }
        let up = &self.tents[..season.tents().min(self.tents.len())];
        if self.stands.tents != up {
            self.stands.tents = up.to_vec();
        }
        &self.stands
    }

    /// The skaters out at `season` about the tents of the last [`Fair::stands`], the farthest
    /// first.
    pub fn skaters(&mut self, season: Season) -> Vec<Piece> {
        let Some(step) = season.step() else {
            return Vec::new();
        };
        let visit = (season.stay_up(), season.open_ms / COME_MS);
        if self.rounds.as_ref().is_none_or(|r| r.0 != visit) {
            self.rounds = Some((visit, self.rounds_of(visit)));
        }
        let rounds = self.rounds.iter().flat_map(|r| &r.1);
        let mut out: Vec<(Spot, Look)> = (0..)
            .zip(rounds)
            .filter_map(|(who, round)| {
                let step = step.checked_sub(round.late)?;
                let (at, right, moves) = place(&round.spots, step)?;
                let stroke = moves && step / STROKE % 2 == 1;
                Some((at, Look { who, right, stroke }))
            })
            .collect();
        out.sort_by_key(|(at, look)| (at.1, look.who));
        let pieces = (0..).zip(out);
        pieces
            .filter_map(|(place, (at, look))| self.piece(place, at, look))
            .collect()
    }

    /// The round of every skater in the visit. Each goes about it in the first manner in which
    /// it only meets the others, or in the one that keeps it apart from them the most.
    fn rounds_of(&self, (stay, number): Visit) -> Vec<Round> {
        let up = self.tents.iter().take(stay).map(|t| t.1).collect();
        let doors = self.ways.open(up);
        let number = usize::try_from(number).unwrap_or(0);
        let round = |who: usize, manner: usize| {
            let late = who * APART + who / doors.up.len().max(1) * BEHIND;
            let steps = visit_steps().saturating_sub(late);
            let spots = self.ways.round((who, manner), &doors, number, steps);
            Round { late, spots }
        };
        let count = skaters_at(stay);
        let mut rounds: Vec<Round> = (0..count).map(|who| round(who, 0)).collect();
        // Twice, as one who has chosen may still meet one who chose later.
        for who in (0..count).chain(0..count) {
            let beside = |round: &Round| {
                let others = rounds.iter().enumerate().filter(|(n, _)| *n != who);
                others.map(|(_, r)| r.beside(round)).max().unwrap_or(0)
            };
            let mut least = beside(&rounds[who]);
            let mut best = None;
            for manner in 0..ways::MANNERS {
                if least <= MEETS {
                    break;
                }
                let round = round(who, manner);
                let much = beside(&round);
                if much < least {
                    (least, best) = (much, Some(round));
                }
            }
            if let Some(best) = best {
                rounds[who] = best;
            }
        }
        rounds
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

#[cfg(test)]
impl Fair {
    /// Where the feet of every skater are at each step of visit `number`, while `stay` tents
    /// stand to its end.
    pub(crate) fn feet(&self, stay: usize, number: u64) -> Vec<Vec<Option<Spot>>> {
        let at = |r: &Round, step: usize| r.spots.get(step.checked_sub(r.late)?).copied();
        let feet = |r| (0..visit_steps()).map(|step| at(r, step)).collect();
        self.rounds_of((stay, number)).iter().map(feet).collect()
    }
}

/// The steps of a whole visit.
fn visit_steps() -> usize {
    usize::try_from(STAY_MS / STEP_MS).unwrap_or(0)
}

/// Where a skater of `round` is at `step`, whether facing right, and whether moving; `None`
/// once inside. One who halts looks the way of the last step across.
fn place(round: &[Spot], step: usize) -> Option<(Spot, bool, bool)> {
    let at = *round.get(step)?;
    let moves = round.get(step + 1).is_some_and(|p| *p != at);
    let across = |p: &&Spot| p.0 != at.0;
    let ahead = round.iter().skip(step).take(AHEAD + 1).find(across);
    let behind = || round[..step].iter().rev().find(across);
    let right = match ahead {
        Some(p) => p.0 > at.0,
        None => behind().is_none_or(|p| p.0 < at.0),
    };
    Some((at, right, moves))
}
