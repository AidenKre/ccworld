//! Where each dory of a ship fishes and the way it rows there. A dory keeps its usual spot when
//! that is on open water, rowing straight to it when the straight row is open too and round
//! whatever is in the way when it is not. A dory whose usual spot is blocked takes the open spot
//! beside its ship nearest the usual one that a way over open water reaches, clear of its ship
//! and its crewmates. Past the picture's edge is not open water, so a dory whose usual spot
//! would cut it, or its lantern's glow, off fishes inside the picture instead, on its ship's
//! inner side when nowhere nearer is open. A dory with no open water in reach has no plan and
//! is never drawn.
//!
//! Plans depend on the ship's place alone, so each is worked out once and remembered.
//!
//! Must not know: time, a dory's phase, how a dory is drawn.

use std::cell::OnceCell;
use std::sync::{Arc, Mutex, PoisonError};

use super::super::fixed::{Fx, fx};
use super::super::fleet_draw::ShipDraw;
use super::super::geo::View;
use super::super::ship::hull_len;
use super::search::{Open, Reach, index, line};
use super::water::{Water, clear};
use super::{BOAT_W, GAP_X, MAX_DORIES, PITCH_Y, dory_box, dory_size, half_width, spot};

/// How a dory rows between the hull and its spot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// In a straight line from the end of the hull on the spot's side, as the sprite is drawn.
    Straight,
    /// Through these screen points at rest, from the hull to the spot, each a step from the last.
    Round(Vec<(i32, i32)>),
}

/// Where one dory fishes and how it gets there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Plan {
    /// The world offset of the spot from the ship, as `spot` gives it.
    pub(super) off: (Fx, Fx),
    /// Whether its bow points right.
    pub(super) right: bool,
    /// Its way between the hull and the spot.
    pub(super) way: Way,
}

/// The plans of one ship's dories, by index.
pub(super) type Plans = Arc<Vec<Option<Plan>>>;

/// What a ship's plans are worked out from: the view, key, place and rig.
type Key = (View, u64, Fx, Fx, i32);

/// A spot taken in place of a blocked one: its world offset from the ship and the way to it.
type Moved = ((Fx, Fx), Vec<(i32, i32)>);

/// An area beside a ship, as world offsets: (x range, y range).
type Area = ((Fx, Fx), (Fx, Fx));

/// A spot tried in place of a blocked one, ranked: (steps plus distance, y, x), the world
/// offset, and the side of the hull it is reached from.
type Ranked = ((u32, i32, i32), (Fx, Fx), usize);

/// Ships whose plans are remembered: twelve ships fit with room for some that left.
const REMEMBERED: usize = 32;
/// The spacing of the spots tried in place of a blocked one, in world units.
const STEP: i32 = 2;
/// How far from the hull's end a spot in place of a blocked one may lie, in world units: as
/// far as the fourth column of slots.
const REACH: i32 = GAP_X + 3 * (BOAT_W + GAP_X);
/// How far above or below the waterline the slots reach, in world units: a row and a half.
const SLOT_DEPTH: i32 = PITCH_Y * 3 / 2;
/// How much room, in pixels, a way round an obstacle may take beyond the spots tried.
const DETOUR: i32 = 24;
/// How far above or below the waterline a spot in place of a blocked one may lie when none
/// nearer is open, in world units: four rows.
const WIDE_ROWS: i32 = 4 * PITCH_Y;
/// How far from the hull's end a spot in place of a blocked one may lie when none nearer is
/// open, in world units: as far as the sixth column of slots. With `WIDE_ROWS` it holds every
/// dory of a ship whose outer side the picture's edge cuts off, as a sloop's in the bottom
/// right corner of a 136 x 40 window is, on its inner side.
const WIDE_REACH: i32 = REACH + 2 * (BOAT_W + GAP_X);

#[cfg(test)]
thread_local! {
    /// Set while this thread plans without what is remembered.
    static UNREMEMBERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with every plan worked out afresh on this thread, for tests that judge what the
/// memory of plans hands out.
#[cfg(test)]
pub(crate) fn unremembered<T>(f: impl FnOnce() -> T) -> T {
    UNREMEMBERED.set(true);
    let made = f();
    UNREMEMBERED.set(false);
    made
}

/// The plans of `ship`'s dories at `view`'s zoom on `water`, which must be `view`'s own: the
/// plans are remembered by view.
pub(super) fn plans(view: &View, water: &Water, ship: &ShipDraw) -> Plans {
    static SEEN: Mutex<Vec<(Key, Plans)>> = Mutex::new(Vec::new());
    #[cfg(test)]
    if UNREMEMBERED.get() {
        return Arc::new(Planner::new(view, water, ship).all());
    }
    let rig = hull_len(ship.look.rig);
    let key = (*view, ship.key, ship.x, ship.y, rig);
    let found = SEEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, p)| Arc::clone(p));
    if let Some(p) = found {
        return p;
    }
    let made: Plans = Arc::new(Planner::new(view, water, ship).all());
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if seen.len() >= REMEMBERED {
        seen.remove(0);
    }
    seen.push((key, Arc::clone(&made)));
    made
}

/// The room, across and down, round a dory's box that its drift can take it into: the sway
/// moves it 2.5 world units along the ship and the bob 0.6 across, each rounded up.
pub(super) fn drift_room(view: &View) -> (i32, i32) {
    (view.len(fx(3), 1), 1)
}

/// Whether two inclusive boxes share a pixel.
fn meet(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 <= b.2 && b.0 <= a.2 && a.1 <= b.3 && b.1 <= a.3
}

/// A box grown by `by` pixels across and down.
fn grow(b: (i32, i32, i32, i32), by: (i32, i32)) -> (i32, i32, i32, i32) {
    (b.0 - by.0, b.1 - by.1, b.2 + by.0, b.3 + by.1)
}

/// Works out the plans of one ship.
struct Planner<'a> {
    /// The camera.
    view: &'a View,
    /// The water of the view.
    water: &'a Water,
    /// The ship.
    ship: &'a ShipDraw,
    /// The ship's hull length.
    hull: Fx,
    /// The points a dory leaves from on the east and the west end of the hull, at rest.
    starts: [(i32, i32); 2],
    /// The ship's sprite with its reflection, and the sky over it, which no dory may enter.
    body: (i32, i32, i32, i32),
    /// The window searched for ways.
    window: (i32, i32, i32, i32),
    /// The open points of the window, worked out when first needed.
    open: OnceCell<Open<'a>>,
    /// The reach from each start, searched when first needed; `None` inside when the start is
    /// itself blocked.
    reach: [OnceCell<Option<Reach>>; 2],
}

impl<'a> Planner<'a> {
    /// The planner of `ship`.
    fn new(view: &'a View, water: &'a Water, ship: &'a ShipDraw) -> Planner<'a> {
        let hull = hull_len(ship.look.rig);
        let (sx, wl) = view.to_screen(ship.x, ship.y);
        let half = view.len(half_width(hull), 5);
        let (x0, _, x1, _) = dory_box(view, (0, 0));
        let starts = [(sx + half, wl), (sx - half - (x1 - x0 + 1), wl)];
        let (bx0, _) = view.to_screen(ship.x - half_width(hull), ship.y);
        let (bx1, _) = view.to_screen(ship.x + half_width(hull), ship.y);
        let body = (bx0, i32::MIN / 2, bx1, wl + 2 + 3 * view.k);
        let far = half_width(hull) + fx(WIDE_REACH + BOAT_W);
        let (lx, ty) = view.to_screen(ship.x - far, ship.y - fx(WIDE_ROWS));
        let (rx, by) = view.to_screen(ship.x + far, ship.y + fx(WIDE_ROWS));
        let window = (
            lx - DETOUR,
            ty - DETOUR,
            rx - lx + 2 * DETOUR,
            by - ty + 2 * DETOUR,
        );
        Planner {
            view,
            water,
            ship,
            hull,
            starts,
            body,
            window,
            open: OnceCell::new(),
            reach: [OnceCell::new(), OnceCell::new()],
        }
    }

    /// The plan of every dory, in order, each clear of the ones before it.
    fn all(self) -> Vec<Option<Plan>> {
        let room = drift_room(self.view);
        let usual: Vec<(Fx, Fx, bool)> = (0..MAX_DORIES)
            .map(|j| spot(self.ship.key, j, self.hull))
            .collect();
        // Every spot taken so far, and those of them that are not their dory's usual one: the
        // usual spots are laid out clear of each other already.
        let mut taken: Vec<(i32, i32, i32, i32)> = Vec::new();
        let mut moved: Vec<(i32, i32, i32, i32)> = Vec::new();
        let mut plans = Vec::with_capacity(MAX_DORIES);
        for (j, &(ox, oy, right)) in usual.iter().enumerate() {
            let rest = self.rest((ox, oy));
            let free = clear(self.view, self.water, rest, room) && !self.meets(&moved, rest);
            let kept = free.then(|| self.way_to((ox, oy))).flatten();
            let plan = if let Some(way) = kept {
                Some(Plan {
                    off: (ox, oy),
                    right,
                    way,
                })
            } else {
                // Spots still to be taken by the dories after this one stay theirs.
                let held: Vec<_> = usual[j + 1..]
                    .iter()
                    .map(|&(x, y, _)| self.rest((x, y)))
                    .filter(|&p| clear(self.view, self.water, p, room))
                    .collect();
                self.instead((ox, oy), &taken, &held)
                    .map(|(off, way)| Plan {
                        off,
                        right,
                        way: Way::Round(way),
                    })
            };
            if let Some(p) = &plan {
                let b = self.box_at(self.rest(p.off));
                taken.push(b);
                if p.off != (ox, oy) {
                    moved.push(b);
                }
            }
            plans.push(plan);
        }
        plans
    }

    /// The screen point of a spot at rest.
    fn rest(&self, (ox, oy): (Fx, Fx)) -> (i32, i32) {
        self.view.to_screen(self.ship.x + ox, self.ship.y + oy)
    }

    /// A dory's box at `at` with the room its drift takes and a pixel between it and the next.
    fn box_at(&self, at: (i32, i32)) -> (i32, i32, i32, i32) {
        let (rx, ry) = drift_room(self.view);
        grow(dory_box(self.view, at), (rx + 1, ry + 1))
    }

    /// Whether a dory at `at` would meet any of `taken`.
    fn meets(&self, taken: &[(i32, i32, i32, i32)], at: (i32, i32)) -> bool {
        let b = self.box_at(at);
        taken.iter().any(|t| meet(b, *t))
    }

    /// The way to the usual spot `off`: straight when every step of the straight row from the
    /// end of the hull on its side is open, else round from that end if it is open.
    fn way_to(&self, off: (Fx, Fx)) -> Option<Way> {
        let side = usize::from(off.0 <= 0);
        let (from, to) = (self.starts[side], self.rest(off));
        // The sprite's middle may lie a pixel off the ship's point, and the steps of the drawn
        // row round to the nearest pixel.
        let (rx, ry) = drift_room(self.view);
        let row_room = (rx + 2, ry + 1);
        let straight = line(from, to).all(|p| clear(self.view, self.water, p, row_room));
        if straight {
            return Some(Way::Straight);
        }
        self.round(side, to).map(Way::Round)
    }

    /// The reach from the end of the hull on `side` (0 east, 1 west), or from the open water
    /// nearest it when the end itself lies over something; `None` when no open water is that
    /// near.
    fn reach(&self, side: usize) -> Option<&Reach> {
        self.reach[side]
            .get_or_init(|| {
                let (sx, sy) = self.starts[side];
                let open = self.open();
                let near = dory_size(self.view);
                let mut round: Vec<(i32, i32)> = (-near..=near)
                    .flat_map(|dy| (-near..=near).map(move |dx| (dx, dy)))
                    .collect();
                round.sort_by_key(|&(dx, dy)| (dx * dx + dy * dy, dy, dx));
                round
                    .into_iter()
                    .map(|(dx, dy)| (sx + dx, sy + dy))
                    .find(|&p| index(open.window, p).is_some() && open.at(self.view, p))
                    .map(|start| Reach::new(open, start))
            })
            .as_ref()
    }

    /// The open points of the window.
    fn open(&self) -> &Open<'a> {
        self.open
            .get_or_init(|| Open::new(self.view, self.water, self.window))
    }

    /// The way round from the start on `side` to `to`, if it is reached.
    fn round(&self, side: usize, to: (i32, i32)) -> Option<Vec<(i32, i32)>> {
        self.reach(side)?.way(self.view, self.open(), to)
    }

    /// The open spot that is clear of the ship, of `taken` and of `held` and reached over open
    /// water from the end of the hull on its side (or the other end when the dory's own cannot
    /// reach it), with the way to it. Spots within the slots' own reach on the dory's side come
    /// first, then any beside the ship, then any in a wider area round it (`WIDE_REACH`,
    /// `WIDE_ROWS`), which a ship whose other side the picture's edge cuts off needs. Within each, a spot it can row to in a straight line
    /// comes first; among those, and among the rest when there is none, the one with the fewest
    /// steps rowed plus pixels from `usual`, then the highest and the leftmost, so a spot across
    /// a breakwater does not win over one beside the ship.
    fn instead(
        &self,
        usual: (Fx, Fx),
        taken: &[(i32, i32, i32, i32)],
        held: &[(i32, i32)],
    ) -> Option<Moved> {
        let half = half_width(self.hull);
        let near = fx(GAP_X + 2 * (BOAT_W + GAP_X));
        let own = if usual.0 > 0 {
            (half + fx(GAP_X), half + near)
        } else {
            (-half - near - fx(BOAT_W), -half - fx(GAP_X + BOAT_W))
        };
        let slots = (own, (-fx(SLOT_DEPTH), fx(SLOT_DEPTH)));
        let far = half + fx(REACH + BOAT_W);
        let beside = ((-far, far), (-fx(2 * PITCH_Y), fx(3 * PITCH_Y)));
        let wider = half + fx(WIDE_REACH + BOAT_W);
        let wide = ((-wider, wider), (-fx(WIDE_ROWS), fx(WIDE_ROWS)));
        let held: Vec<_> = held.iter().map(|&p| self.box_at(p)).collect();
        [slots, beside, wide]
            .into_iter()
            .find_map(|area| self.nearest_in(area, usual, taken, &held))
    }

    /// [`Planner::instead`] within one area, given as world offsets (x range, y range).
    fn nearest_in(
        &self,
        ((x0, x1), (y0, y1)): Area,
        usual: (Fx, Fx),
        taken: &[(i32, i32, i32, i32)],
        held: &[(i32, i32, i32, i32)],
    ) -> Option<Moved> {
        let step = usize::try_from(STEP).unwrap_or(1);
        let tries = (x0 / fx(1)..=x1 / fx(1)).step_by(step).flat_map(|cx| {
            (y0 / fx(1)..=y1 / fx(1))
                .step_by(step)
                .map(move |cy| (fx(cx), fx(cy)))
        });
        let aim = self.rest(usual);
        let mut ranked: Vec<Ranked> = Vec::new();
        for off in tries {
            let at = self.rest(off);
            let b = self.box_at(at);
            if meet(b, self.body)
                || taken.iter().chain(held).any(|t| meet(b, *t))
                || !self.open().at(self.view, at)
            {
                continue;
            }
            let apart = (at.0 - aim.0)
                .unsigned_abs()
                .max((at.1 - aim.1).unsigned_abs());
            let own = usize::from(off.0 <= 0);
            let found = [own, 1 - own].into_iter().find_map(|side| {
                let n = self.reach(side)?.steps_to(at)?;
                Some((n, side))
            });
            if let Some((n, side)) = found {
                ranked.push(((n + apart, off.1, off.0), off, side));
            }
        }
        ranked.sort_unstable();
        let open = self.open();
        let straight = ranked.iter().find_map(|&(_, off, side)| {
            let from = self.reach(side)?.start;
            let at = self.rest(off);
            line(from, at)
                .all(|p| open.at(self.view, p))
                .then(|| (off, line(from, at).collect()))
        });
        straight.or_else(|| {
            let &(_, off, side) = ranked.first()?;
            self.round(side, self.rest(off)).map(|way| (off, way))
        })
    }
}
