//! The men who meet the ships: for each ship tied up at the wooden docks and waiting for the
//! person, one walks out of the lighthouse with a lantern, stands beside its wharf, lights a
//! small fire there when the wait is long, and walks home when the ship is answered. At most
//! four are out, one for each berth. A man is a picture to lay over the cells, as an owl is;
//! the prints he leaves in the snow are painted into the scene and fade.
//!
//! Must not know: sessions, files, cells, why a ship waits.

mod sprite;
#[cfg(test)]
mod tests;
mod way;

use std::sync::Arc;

use ccworld_term::{Picture, Rgb};

use super::canvas::Alpha;
use super::cutout::cutout;
use super::fleet_draw::Piece;
use super::geo::{LIGHT, View};
use sprite::{FLAMES, Look};
use way::{FIRES, Ground, Spot, is_west};

pub use way::PLACES;

/// How long a man takes for a step of one pixel.
pub const STEP_MS: u64 = 400;
/// How long a ship waits before the man beside it lights a fire.
pub const FIRE_MS: u64 = 600_000;
/// The first half of the key of every piece: no ship, dory, rack or owl has it.
pub const KEY: u64 = u64::MAX - 1;
/// How many pieces there can be: the men and a fire on each wharf.
pub const SLOTS: u32 = 6;
/// The most steps taken for one frame when the clock has jumped ahead: more than any way has.
const CATCH_UP: u64 = 120;
/// How many steps the man before must be from the door for the next to come out, so that two
/// on one way are seen as two.
const APART: usize = 7;
/// The colour a print presses into the snow: a clear blue. A grey or a dark one is taken for the
/// needles, trunks and rocks the ways pass between.
const PRINT: Rgb = Rgb::new(28, 88, 222);
/// How strongly a print shows as it fills with snow, out of 256: each for `FADE_STEPS`.
const FADING: [Alpha; 4] = [230, 170, 110, 60];
/// How many steps' time a print keeps each strength: half a minute.
const FADE_STEPS: u64 = 75;
/// Room round a man's feet, more than any look reaches.
const AROUND: i32 = 8;

/// A ship at a berth of the wooden docks that waits for the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    /// Which ship it is.
    pub ship: u64,
    /// How long it has waited, in milliseconds.
    pub waited_ms: u64,
    /// Whether it lies at its berth, and is not still sailing to it.
    pub moored: bool,
}

/// A mark in the snow: the pixel, and how strongly it shows out of 256.
pub type Print = (i32, i32, Alpha);

/// Presses `prints` into `c`.
pub fn paint_prints(c: &mut super::canvas::Canvas, prints: &[Print]) {
    for &(x, y, alpha) in prints {
        c.blend(x, y, PRINT, alpha);
    }
}

/// One man.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Man {
    /// Steps from the lighthouse: 0 is inside, 1 the door.
    steps: usize,
    /// He took a step the last time he could.
    walking: bool,
    /// He faces right.
    right: bool,
    /// The ship whose wait he lit the fire for.
    lit: Option<u64>,
}

/// The men, the ground they walk and the prints they left.
#[derive(Debug)]
pub struct Wharfmen {
    men: [Man; PLACES],
    /// The prints that still show, each with the step it was made at.
    prints: Vec<(Spot, u64)>,
    /// The step the men stand at.
    step: u64,
    /// Whether nobody has seen the men where they are: at the start, and after a time out of
    /// sight. The next frame puts them where they belong.
    unseen: bool,
    /// Worked out when the first man is called.
    ground: Option<Ground>,
    /// The pictures of the looks shown so far, with where each lies from the feet.
    kept: Vec<(Look, Arc<Picture>, Spot)>,
    /// What the last frame showed, and the lighthouse's foot in it; `None` when a step has
    /// been taken since.
    foot: Option<Spot>,
    pieces: Vec<Piece>,
    pressed: Vec<Print>,
}

impl Default for Wharfmen {
    fn default() -> Wharfmen {
        Wharfmen {
            men: [Man::default(); PLACES],
            prints: Vec::new(),
            step: 0,
            unseen: true,
            ground: None,
            kept: Vec::new(),
            foot: None,
            pieces: Vec::new(),
            pressed: Vec::new(),
        }
    }
}

impl Wharfmen {
    /// Has the next frame put every man where he belongs without a walk: for a picture drawn
    /// again after nobody could see it.
    pub fn settle(&mut self) {
        self.unseen = true;
    }

    /// Forgets all that is kept only to save work, for tests that judge what is kept.
    #[cfg(test)]
    pub(crate) fn cool(&mut self) {
        (self.ground, self.foot) = (None, None);
        self.kept.clear();
    }

    /// Walks the men to `t_ms` on the animation clock for the ships of `calls`, by berth. A
    /// clock that steps back moves nobody. With no ship calling and nothing left to see,
    /// nothing is worked out.
    pub fn walk(&mut self, calls: &[Option<Call>; PLACES], t_ms: u64) {
        let now = t_ms / STEP_MS;
        let gone = now.saturating_sub(self.step);
        for print in &mut self.prints {
            print.1 = print.1.min(now);
        }
        let stepped = now != self.step;
        self.step = now;
        let unseen = std::mem::take(&mut self.unseen);
        let idle = self.men.iter().all(|m| m.steps == 0);
        if idle && calls.iter().all(Option::is_none) {
            self.fade(stepped);
            return;
        }
        let ground = self.ground.get_or_insert_with(Ground::new);
        let lengths = [0, 1, 2, 3].map(|place| ground.way(place).len());
        if unseen {
            self.foot = None;
            for (place, man) in self.men.iter_mut().enumerate() {
                man.put(calls[place].as_ref(), lengths[place]);
                man.right = !is_west(place);
            }
        } else {
            for ago in (0..gone.min(CATCH_UP)).rev() {
                self.step_all(calls, now - ago);
            }
        }
        for ((man, call), length) in self.men.iter_mut().zip(calls).zip(lengths) {
            let lit = man.lit;
            man.tend(call.as_ref(), length);
            if man.lit != lit {
                self.foot = None;
            }
        }
        self.fade(stepped);
    }

    /// Moves every man one step, at step `now`: outward while his berth calls, else home.
    fn step_all(&mut self, calls: &[Option<Call>; PLACES], now: u64) {
        let Some(ground) = &self.ground else { return };
        for place in 0..PLACES {
            let way = ground.way(place);
            let door_free = (0..PLACES).all(|other| {
                other == place
                    || is_west(other) != is_west(place)
                    || !(1..APART).contains(&self.men[other].steps)
            });
            let man = &mut self.men[place];
            let was = man.steps;
            man.steps = match calls[place] {
                Some(call) if was == 0 => usize::from(call.moored && door_free),
                Some(_) => (was + 1).min(way.len()),
                None => was.saturating_sub(1),
            };
            let still = man.steps == was;
            if !still || man.walking {
                self.foot = None;
            }
            man.walking = !still;
            let at = |steps: usize| steps.checked_sub(1).and_then(|i| way.get(i));
            let (from, to) = (at(was), at(man.steps));
            if let (Some(from), Some(to)) = (from, to)
                && from.at.0 != to.at.0
            {
                man.right = to.at.0 > from.at.0;
            } else if was == 0 || man.steps == way.len() {
                // At the door he looks the way he will go, and at the wharf towards the ship.
                man.right = !is_west(place);
            }
            if let Some(print) = to.filter(|_| man.walking).and_then(|s| s.print) {
                self.prints.retain(|p| p.0 != print);
                self.prints.push((print, now));
            }
        }
    }

    /// Forgets the prints the snow has filled. What still changes by itself, the prints and the
    /// flames, is laid out anew when the clock has `stepped`.
    fn fade(&mut self, stepped: bool) {
        if stepped && (!self.prints.is_empty() || self.men.iter().any(|m| m.lit.is_some())) {
            self.foot = None;
        }
        let now = self.step;
        self.prints.retain(|p| strength(now - p.1).is_some());
    }

    /// The pictures of the men and their fires over `view`, and the prints on its snow.
    pub fn shown(&mut self, view: &View) -> (&[Piece], &[Print]) {
        let foot = view.to_screen(LIGHT.0, LIGHT.1);
        if self.foot != Some(foot) {
            self.foot = Some(foot);
            self.pressed.clear();
            let now = self.step;
            self.pressed.extend(self.prints.iter().filter_map(|p| {
                strength(now - p.1).map(|alpha| (foot.0 + p.0.0, foot.1 + p.0.1, alpha))
            }));
            self.pieces = self.lay(foot);
        }
        (&self.pieces, &self.pressed)
    }

    /// The pieces with the lighthouse's foot at `foot`.
    fn lay(&mut self, foot: Spot) -> Vec<Piece> {
        let Some(ground) = self.ground.take() else {
            return Vec::new();
        };
        let burns = |west: bool| {
            let men = self.men.iter().enumerate();
            men.into_iter()
                .any(|(place, man)| is_west(place) == west && man.lit.is_some())
        };
        let mut all: Vec<(bool, u32, Spot, bool, Look)> = Vec::new();
        for (slot, (place, man)) in (0..).zip(self.men.iter().enumerate()) {
            let way = ground.way(place);
            if let Some(step) = man.steps.checked_sub(1).and_then(|i| way.get(i)) {
                let look = Look::Man {
                    right: man.right,
                    stride: man.walking && man.steps.is_multiple_of(2),
                    lantern: man.walking || !burns(is_west(place)),
                };
                all.push((is_west(place), slot, step.at, step.cut, look));
            }
        }
        let flame = usize::try_from(self.step).unwrap_or(0) % FLAMES;
        for ((slot, west), at) in (4..).zip([true, false]).zip(FIRES) {
            if burns(west) {
                all.push((west, slot, at, false, Look::Fire(flame)));
            }
        }
        // The nearer over the farther. Two wharves' pieces never meet, so each counts its own.
        all.sort_by_key(|p| (p.0, p.2.1));
        let mut pieces = Vec::with_capacity(all.len());
        let mut below = [0, 0];
        for (west, slot, at, cut, look) in all {
            let wharf = &mut below[usize::from(west)];
            // Every ship's first order is 3, and a ship is nearer than all of this. The fish
            // rack's is 0, and the men of the east wharf walk before it. Their third piece is
            // the fire, which the man it shares an order with never comes near.
            let order = (*wharf + i32::from(!west)).min(2);
            *wharf += 1;
            if let Some((picture, from)) = self.picture(at, look, cut.then_some(&ground)) {
                pieces.push(Piece {
                    key: (KEY, slot),
                    at: (foot.0 + at.0 + from.0, foot.1 + at.1 + from.1),
                    picture,
                    order,
                    foot: foot.1 + at.1,
                });
            }
        }
        self.ground = Some(ground);
        pieces
    }

    /// The picture of `look` with its feet at `at` and where it lies from them, without what
    /// the things of `ground` hide; `None` when they hide all of it. One that nothing hides,
    /// with no `ground`, is made once and kept.
    fn picture(
        &mut self,
        at: Spot,
        look: Look,
        ground: Option<&Ground>,
    ) -> Option<(Arc<Picture>, Spot)> {
        let kept = self.kept.iter().find(|k| ground.is_none() && k.0 == look);
        if let Some((_, picture, from)) = kept {
            return Some((Arc::clone(picture), *from));
        }
        let hidden = |x: i32, y: i32| {
            ground.is_some_and(|g| g.hidden((at.0 + x - AROUND, at.1 + y - AROUND), at.1))
        };
        let paint = |c: &mut _| sprite::paint(c, (AROUND, AROUND), look, &hidden);
        let (picture, (x, y)) = cutout((2 * AROUND, 2 * AROUND), &paint)?;
        let made = (Arc::new(picture), (x - AROUND, y - AROUND));
        if ground.is_none() {
            self.kept.push((look, Arc::clone(&made.0), made.1));
        }
        Some(made)
    }
}

impl Man {
    /// Puts him where he belongs with nobody watching: as far along his way of `length` steps
    /// as `call` has waited, and no nearer the door than he was; inside without a call.
    fn put(&mut self, call: Option<&Call>, length: usize) {
        let walked = |c: &Call| usize::try_from(c.waited_ms / STEP_MS).unwrap_or(length);
        self.steps = call.map_or(0, |c| walked(c).max(self.steps).min(length));
        self.walking = false;
    }

    /// Lights the fire once he stands at the end of his way of `length` steps and `call` has
    /// waited long enough. It burns until that ship is answered, whatever the clock does.
    fn tend(&mut self, call: Option<&Call>, length: usize) {
        self.lit = call
            .filter(|_| self.steps == length)
            .filter(|c| self.lit == Some(c.ship) || c.waited_ms >= FIRE_MS)
            .map(|c| c.ship);
    }
}

/// How strongly a print `age` steps old shows; `None` once it is filled.
fn strength(age: u64) -> Option<Alpha> {
    let stage = usize::try_from(age / FADE_STEPS).ok()?;
    FADING.get(stage).copied()
}
