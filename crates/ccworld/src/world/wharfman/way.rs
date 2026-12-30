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

/// The corners of the way to each standing place. A way keeps above the rows a ship's label
/// takes, so the west ones follow the crest behind the pines there. It ends on the snow at the
/// landward end of the wharf, clear of the hulls and of the cells a ship's label or its
/// selection brackets take. The two men of a wharf stand apart, with room for the fire between
/// them.
const CORNERS: [&[Spot]; PLACES] = [
    &[
        (0, 1),
        (-3, 0),
        (-7, -2),
        (-9, -3),
        (-19, -3),
        (-21, -1),
        (-25, -1),
        (-29, 0),
    ],
    &[(0, 1), (6, 2), (12, 1), (18, 1), (20, 0), (27, 0)],
    &[(0, 1), (-3, 0), (-7, -2), (-9, -3), (-23, -3)],
    &[(0, 1), (6, 2), (12, 1), (22, 1)],
];

/// Where the fire of the west and of the east wharf burns.
pub const FIRES: [Spot; 2] = [(-26, -2), (30, 2)];

/// How many pixels of a way lie from the start of one print to the start of the next.
const PRINT_EVERY: usize = 4;
/// How many of them the print takes. Prints and gaps of a cell's width make an even broken
/// line; shorter ones get lost in the speckle of the snow.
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
    /// The pixel of snow his foot marks; `None` between two prints and where no snow is seen.
    pub print: Option<Spot>,
    /// Whether something nearer covers part of him here.
    pub cut: bool,
}

/// How far a man reaches from his feet: left, up, right and down, his lantern's light included.
pub const REACH: (i32, i32, i32, i32) = (3, 5, 3, 0);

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
    /// Everything on the home island that could hide a man.
    things: Vec<Thing>,
}

impl Ground {
    /// Works the ways out.
    pub fn new() -> Ground {
        // Any view of the composer's gives the same: see the top of this file.
        let view = View::sized(136, 40);
        let things = things(&view);
        let ways = CORNERS.map(|corners| {
            let steps = walked(corners);
            (0_usize..)
                .zip(steps)
                .map(|(i, at)| Step {
                    at,
                    print: Some(at).filter(|&p| {
                        i % PRINT_EVERY < PRINT_LONG && on_snow(&view, p) && !hides(&things, p, p.1)
                    }),
                    cut: around(at).any(|spot| hides(&things, spot, at.1 + 1)),
                })
                .collect()
        });
        Ground { ways, things }
    }

    /// The way to `place`.
    pub fn way(&self, place: usize) -> &[Step] {
        self.ways.get(place).map_or(&[], Vec::as_slice)
    }

    /// Whether something nearer than a man whose feet are on row `feet` covers `spot`.
    pub fn hidden(&self, spot: Spot, feet: i32) -> bool {
        hides(&self.things, spot, feet + 1)
    }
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
