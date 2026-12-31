//! The ground the men walk: from the door of the lighthouse over open snow to a standing place
//! beside each berth of the wooden docks, one pixel a step, and the things on the land that
//! hide a man who walks behind them. All of it is counted from the lighthouse's foot, so it is
//! the same in every window: the composer's views (`View::sized`) differ only in how much sea
//! lies round the island.
//!
//! Must not know: who walks, when, what a man looks like.

use crate::world::fixed::{Fx, fx};
use crate::world::geo::{CHURCH, HOUSES, LIGHT, PINES, View, land};

#[cfg(test)]
mod tests;

/// The standing places: one for each berth of the wooden docks, in the order of
/// `layout::PIER` (west and east on the wharves' near side, west and east on the far side).
pub const PLACES: usize = 4;

/// A picture pixel, counted from the lighthouse's foot: right, then down.
pub type Spot = (i32, i32);

/// The corners of the way to each standing place. Each comes down from the door over open snow
/// and then turns to its side. A way keeps above the rows a ship's label takes, so the west ones
/// climb to the crest and follow it behind the pines and the house there. A man stands clear of
/// the hulls and of the cells a ship's label or its selection brackets take, his lantern and its
/// light included, and the two of a wharf with the fire between them. The one whose place is
/// nearer the water passes before the fire and before the other.
const CORNERS: [&[Spot]; PLACES] = [
    &[
        (0, 0),
        (0, 2),
        (-7, 2),
        (-8, 1),
        (-8, -1),
        (-21, -1),
        (-22, -2),
        (-25, -2),
    ],
    &[(0, 0), (0, 2), (11, 2), (12, 1), (26, 1)],
    &[
        (0, 0),
        (0, 2),
        (-7, 2),
        (-8, 1),
        (-8, -1),
        (-10, -1),
        (-11, -2),
    ],
    &[(0, 0), (0, 2), (11, 2), (12, 1), (12, -1), (14, -1)],
];

/// Where the fire of the west and of the east wharf burns.
pub const FIRES: [Spot; 2] = [(-18, -3), (20, 0)];

/// How many pixels of a way lie from the start of one print to the start of the next.
const PRINT_EVERY: usize = 4;
/// How many of them the print takes: a boot's length. Prints and gaps of a cell's width make an
/// even broken line; shorter ones get lost in the speckle of the snow.
const PRINT_LONG: usize = 2;

/// Whether `place` is on the west wharf.
pub fn is_west(place: usize) -> bool {
    place.is_multiple_of(2)
}

/// One step of a way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// Where the man's feet are.
    pub at: Spot,
    /// The pixel of snow his foot marks, the near and the far foot in turn; `None` between two
    /// prints and where no snow is seen.
    pub print: Option<Spot>,
    /// Whether something nearer covers part of him here.
    pub cut: bool,
}

/// How far a man or the fire reaches from his feet: left, up, right and down, the edge round him
/// and his lantern's light included.
pub const REACH: (i32, i32, i32, i32) = (6, 9, 6, 1);

/// Something that stands on the land.
#[derive(Clone, Debug)]
struct Thing {
    /// The row it stands on: it hides what stands on a row above that.
    base: i32,
    /// The pixels it covers, as boxes with their ends included: left, top, right, bottom.
    boxes: Vec<(i32, i32, i32, i32)>,
}

impl Thing {
    /// Whether it covers `spot`.
    fn covers(&self, (x, y): Spot) -> bool {
        self.boxes
            .iter()
            .any(|b| (b.0..=b.2).contains(&x) && (b.1..=b.3).contains(&y))
    }
}

/// The ways and what stands beside them.
#[derive(Debug)]
pub struct Ground {
    /// The way to each standing place, the door first.
    ways: [Vec<Step>; PLACES],
    /// Whether something nearer covers part of the fire of the west and of the east wharf.
    fires_cut: [bool; 2],
    /// Everything on the home island that could hide a man.
    things: Vec<Thing>,
}

impl Ground {
    /// Works the ways out.
    pub fn new() -> Ground {
        // Any view of the composer's gives the same: see the top of this file.
        let view = View::sized(136, 40);
        let things = things(&view);
        let cut = |at: Spot| around(at).any(|spot| hides(&things, spot, at.1 + 1));
        let ways = CORNERS.map(|corners| {
            let steps = walked(corners);
            (0_usize..)
                .zip(&steps)
                .map(|(i, &at)| Step {
                    at,
                    print: foot_mark(&steps, i)
                        .filter(|&p| on_snow(&view, p) && !hides(&things, p, p.1)),
                    cut: cut(at),
                })
                .collect()
        });
        Ground {
            ways,
            fires_cut: FIRES.map(cut),
            things,
        }
    }

    /// The way to `place`.
    pub fn way(&self, place: usize) -> &[Step] {
        self.ways.get(place).map_or(&[], Vec::as_slice)
    }

    /// Whether something nearer covers part of the fire at `at`.
    pub fn fire_cut(&self, at: Spot) -> bool {
        (FIRES.iter().zip(self.fires_cut)).any(|(&fire, cut)| fire == at && cut)
    }

    /// Whether something nearer than a man whose feet are on row `feet` covers `spot`.
    pub fn hidden(&self, spot: Spot, feet: i32) -> bool {
        hides(&self.things, spot, feet + 1)
    }
}

/// The pixel a boot marks at step `i` of `steps`, if one does: the near foot's on the way
/// itself, the far foot's one row up. Where he goes up or down the picture his feet are to
/// either side of the way.
fn foot_mark(steps: &[Spot], i: usize) -> Option<Spot> {
    let (x, y) = *steps.get(i)?;
    let near = (i / PRINT_EVERY).is_multiple_of(2);
    let next = steps.get(i + 1).or_else(|| steps.get(i.checked_sub(1)?));
    let upright = next.is_some_and(|n| n.0 == x);
    let mark = match (upright, near) {
        (true, true) => (x + 1, y),
        (true, false) => (x - 1, y),
        (false, true) => (x, y),
        (false, false) => (x, y - 1),
    };
    (i % PRINT_EVERY < PRINT_LONG).then_some(mark)
}

/// Whether one of `things` that stands on row `from` or below it covers `spot`.
fn hides(things: &[Thing], spot: Spot, from: i32) -> bool {
    things.iter().any(|t| t.base >= from && t.covers(spot))
}

/// The pixels a man whose feet are at `at` may paint.
fn around(at: Spot) -> impl Iterator<Item = Spot> {
    let (left, up, right, down) = REACH;
    (at.1 - up..=at.1 + down).flat_map(move |y| (at.0 - left..=at.0 + right).map(move |x| (x, y)))
}

/// Every pixel along `corners`, a step to a neighbouring pixel each.
fn walked(corners: &[Spot]) -> Vec<Spot> {
    let mut all: Vec<Spot> = corners.first().copied().into_iter().collect();
    for pair in corners.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let n = dx.abs().max(dy.abs()).max(1);
        // Rounded half up, so a leg of few rows climbs in the middle of each.
        let along = |d: i32, i: i32| (2 * d * i + n).div_euclid(2 * n);
        all.extend((1..=n).map(|i| (from.0 + along(dx, i), from.1 + along(dy, i))));
    }
    all
}

/// Whether `spot` is land in `view`. The wharves lie over the water, and take no print.
fn on_snow(view: &View, spot: Spot) -> bool {
    let foot = view.to_screen(LIGHT.0, LIGHT.1);
    let (wx, wy) = view.to_world(foot.0 + spot.0, foot.1 + spot.1);
    land(wx, wy) == Some(0)
}

/// The houses, the church and the pines of the home island, as `things` paints them at the
/// scale of `view`.
fn things(view: &View) -> Vec<Thing> {
    let foot = view.to_screen(LIGHT.0, LIGHT.1);
    let at = |p: (Fx, Fx)| {
        let (x, y) = view.to_screen(p.0, p.1);
        (x - foot.0, y - foot.1)
    };
    let mut all: Vec<Thing> = PINES
        .iter()
        .map(|&p| at(p))
        // None is painted where the coast leaves it no ground.
        .filter(|&(x, y)| on_snow(view, (x, y)) && on_snow(view, (x, y - 2)))
        .map(pine)
        .collect();
    all.extend(HOUSES.iter().map(|h| house(view, at((h.x, h.y)), h.w)));
    all.push(house(view, at(CHURCH), fx(9)));
    all.push(bell_tower(view, at(CHURCH)));
    all
}

/// A pine whose trunk stands at `(x, y)`: one tier of needles, a narrower one and a tip.
fn pine((x, y): Spot) -> Thing {
    Thing {
        base: y,
        boxes: vec![(x, y - 3, x, y), (x - 1, y - 1, x + 1, y - 1)],
    }
}

/// A house `wide` world units wide whose front corner is `(x, y)`: the walls, the roof over
/// them and the chimney.
fn house(view: &View, (x, y): Spot, wide: Fx) -> Thing {
    let (w, wall, roof) = (view.len(wide, 4), view.len(fx(4), 2), view.len(fx(4), 2));
    let eaves = y - wall;
    let chimney = view.len(fx(2), 1);
    Thing {
        base: y,
        boxes: vec![
            (x, eaves + 1, x + w - 1, y),
            (x - 1, eaves - roof, x + w, eaves),
            (x + w - 2, eaves - roof - chimney, x + w - 2, eaves),
        ],
    }
}

/// The church's bell tower and spire, left of the hall whose front corner is `(x, y)`.
fn bell_tower(view: &View, (x, y): Spot) -> Thing {
    let (wide, high) = (view.len(fx(3), 2), view.len(fx(11), 5));
    // The spire's top row is one pixel wide.
    let tip = y - high - view.len(fx(6), 3);
    Thing {
        base: y,
        boxes: vec![
            (x - wide, tip + 1, x - 1, y),
            (x - wide, tip, x - wide, tip),
        ],
    }
}
