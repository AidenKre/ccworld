//! The islands of the open water beyond the 136 x 40 view: where each lies, its shape, its
//! ridge and its pines, all from the position alone. The world is cut into cells of
//! `CELL_W` by `CELL_H` units, each row of cells slid sideways by its own amount, and a cell
//! holds at most one island wholly inside it, so a point asks one cell and the list of islands
//! never has to be held.
//!
//! Islands gather in loose groups, with wide empty water between them.
//!
//! A view shows the islands that lie wholly below its horizon and clear of its fishing slots
//! (`layout::fishing_slots`): one the horizon would cut, or one in a ship's way, is left out,
//! land and all. The slots never move for an island.
//!
//! Must not know: sessions, files, cells of the terminal, painting.

#[cfg(test)]
mod tests;

use std::cell::Cell;

use super::super::fixed::{Fx, fx};
use super::super::layout::fishing_slots;
use super::super::rng::{Rng, hash2};
use super::super::ship::{Rig, hull_len};
use super::{COAST, Ellipse, View, clear_of, inside, wobble};

/// The seed of the rows' slides.
const SEED: u64 = 0x151E;
/// The seed of the cells' islands. It and `GROUPS` were picked for the counts in sight at the
/// common window sizes, which the tests hold.
const CELLS: u64 = SEED + 131;
/// The seed of the groups' centres.
const GROUPS: u64 = SEED + 13;
/// The width of a cell in world units.
const CELL_W: i32 = 220;
/// The height of a cell in world units.
const CELL_H: i32 = 140;
/// World y where row 0 starts.
const ROW_0: i32 = -90;
/// The water kept between an island's coast and its cell's edge, so that two islands are
/// never closer than twice this.
const MARGIN: i32 = 30;
/// Out of 100 cells near the middle of a group, how many hold an island, and how many away
/// from every group.
const PRESENT: (u32, u32) = (70, 3);
/// Groups are centred at most one to a square of this many world units.
const GROUP: (i32, i32) = (650, 450);
/// How far a group reaches from its centre, across and down, in world units.
const GROUP_REACH: (i32, i32) = (240, 170);
/// The water kept between a shown island's coast and the hull of any fishing slot.
const BERTH_WATER: i32 = 50;
/// The sea round a fishing slot that its ship's dories take when all are out, as how far to
/// either side, up and down of the middle of its waterline, in world units.
const DORIES: (i32, i32, i32) = (84, 30, 40);
/// One island in this many is a big one.
const BIG_ONE_IN: u32 = 6;
/// The sea of the 136 x 40 view with water round it, as (left, top, right, bottom) in world
/// units: no island reaches into it.
const HOME: (i32, i32, i32, i32) = (-166, -66, 438, 242);
/// How far below the horizon an island's coast must start, in world units, so that its pines
/// stand clear of the sky.
const HEADROOM: i32 = 16;

/// One island: up to three joined ellipses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Isle {
    /// The ellipses; the first `count` are the island, the first of them the largest.
    lobes: [Ellipse; 3],
    /// How many of `lobes` are used.
    count: usize,
    /// Whether it is one of the big ones, which have a ridge.
    pub big: bool,
    /// The box its coast stays in, as an ellipse's centre and half sides.
    pub reach: Ellipse,
    /// The seed of its pines.
    seed: u64,
}

impl Isle {
    /// The ellipses it is made of.
    pub fn lobes(&self) -> &[Ellipse] {
        self.lobes.get(..self.count).unwrap_or(&self.lobes)
    }

    /// Whether the point is on it.
    pub(super) fn covers(&self, x: Fx, y: Fx) -> bool {
        let b = &self.reach;
        // The wobble is nearly the whole cost of a point, so the box turns the sea away first.
        if (x - b.cx).abs() > b.rx || (y - b.cy).abs() > b.ry {
            return false;
        }
        let w = wobble(x, y);
        self.lobes().iter().any(|e| inside(x, y, e, w, 0))
    }

    /// The rock ridge along a big island's back.
    pub fn ridge(&self) -> Option<Ellipse> {
        let [main, ..] = self.lobes;
        self.big.then_some(Ellipse {
            cx: main.cx,
            cy: main.cy - main.ry / 4,
            rx: main.rx * 3 / 5,
            ry: main.ry * 2 / 5,
        })
    }

    /// Where its pines stand: a few on a small island, a wood on a big one.
    pub fn pines(&self) -> impl Iterator<Item = (Fx, Fx)> + '_ {
        let mut rng = Rng::new(self.seed);
        let n = if self.big {
            6 + rng.below(7)
        } else {
            rng.below(4)
        };
        self.lobes().iter().cycle().zip(0..n).map(move |(e, _)| {
            let x = e.cx + rng.range(-e.rx * 3 / 5, e.rx * 3 / 5);
            (x, e.cy + rng.range(-e.ry / 3, e.ry / 2))
        })
    }
}

/// Which islands a view shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// The world y an island's coast must start below.
    top: Fx,
    /// The middles of the waterlines of the view's fishing slots, if they keep islands away.
    berths: Option<[(Fx, Fx); 12]>,
}

impl Shown {
    /// Every island of the world, wherever it lies.
    pub const ALL: Shown = Shown {
        top: Fx::MIN,
        berths: None,
    };
    /// No island at all.
    pub const NONE: Shown = Shown {
        top: Fx::MAX,
        berths: None,
    };

    /// The islands `view` shows. The last view's answer is kept, so a frame that asks costs
    /// nothing more than the one that was drawn at the resize.
    pub fn of(view: &View) -> Shown {
        thread_local! {
            static LAST: Cell<Option<(View, Shown)>> = const { Cell::new(None) };
        }
        if let Some((_, shown)) = LAST.get().filter(|(v, _)| v == view) {
            return shown;
        }
        let shown = Shown {
            top: sea_top(view),
            berths: Some(fishing_slots(view).map(|s| (s.x, s.y))),
        };
        LAST.set(Some((*view, shown)));
        shown
    }

    /// Whether `isle` is shown.
    pub fn shows(&self, isle: &Isle) -> bool {
        isle.reach.cy - isle.reach.ry >= self.top.saturating_add(fx(HEADROOM))
            && !self.berths.iter().flatten().any(|&at| in_the_way(isle, at))
    }
}

/// Whether `isle` crowds the fishing slot whose waterline's middle is at (`x`, `y`): its coast
/// comes within `BERTH_WATER` of the hull, or reaches under the ship's dories.
fn in_the_way(isle: &Isle, (x, y): (Fx, Fx)) -> bool {
    let (half, water) = (hull_len(Rig::Ship) / 2, fx(BERTH_WATER));
    let (side, up, down) = (fx(DORIES.0), fx(DORIES.1), fx(DORIES.2));
    isle.lobes().iter().any(|e| {
        let (x0, y0, x1, y1) = extent(std::slice::from_ref(e));
        let under = x0 < x + side && x1 > x - side && y0 < y + down && y1 > y - up;
        under || !clear_of(e, x, y, half, water)
    })
}

/// The world y of the first sea row of `view`.
pub fn sea_top(view: &View) -> Fx {
    view.to_world(0, view.hz + 1).1
}

/// The row of cells the world y is in.
fn row_of(y: Fx) -> i32 {
    (y - fx(ROW_0)).div_euclid(fx(CELL_H))
}

/// How far the cells of row `r` are slid east.
fn slide(r: i32) -> Fx {
    let span = fx(CELL_W).unsigned_abs();
    i32::try_from(hash2(SEED, r, 0) % span).unwrap_or(0)
}

/// The box of the coasts of `lobes`, as (left, top, right, bottom).
fn extent(lobes: &[Ellipse]) -> (Fx, Fx, Fx, Fx) {
    let start = (Fx::MAX, Fx::MAX, Fx::MIN, Fx::MIN);
    lobes.iter().fold(start, |(x0, y0, x1, y1), e| {
        // One more unit than `COAST` times the radius, for its rounding.
        let (rx, ry) = (e.rx * COAST / 256 + fx(1), e.ry * COAST / 256 + fx(1));
        (
            x0.min(e.cx - rx),
            y0.min(e.cy - ry),
            x1.max(e.cx + rx),
            y1.max(e.cy + ry),
        )
    })
}

/// The ellipses of an island round (0, 0), and how many of them there are.
fn shape(rng: &mut Rng, big: bool) -> ([Ellipse; 3], usize) {
    let side = if rng.below(2) == 0 { -1 } else { 1 };
    let lobe = |cx, cy, rx, ry| Ellipse { cx, cy, rx, ry };
    let mut units = |lo: i32, hi: i32| rng.range(fx(lo), fx(hi));
    if big {
        let (rx, ry) = (units(42, 51), units(17, 23));
        let second = lobe(
            side * (rx - fx(4)),
            units(-10, 11),
            units(24, 31),
            units(10, 16),
        );
        let third = lobe(
            -side * (rx * 3 / 4),
            units(-12, 13),
            units(16, 23),
            units(8, 13),
        );
        let count = if units(0, 2) < fx(1) { 2 } else { 3 };
        return ([lobe(0, 0, rx, ry), second, third], count);
    }
    let rx = units(12, 29);
    let ry = (rx * units(32, 52) / fx(100)).max(fx(5));
    let cy = units(-6, 7) * (ry / 256) / 8;
    let second = lobe(side * (rx * 3 / 4), cy, rx * 3 / 5, ry * 3 / 4);
    let count = if units(0, 3) < fx(1) { 2 } else { 1 };
    ([lobe(0, 0, rx, ry), second, second], count)
}

/// Whether the world point is in the reach of a group of islands.
fn grouped((x, y): (Fx, Fx)) -> bool {
    let (w, h) = (fx(GROUP.0), fx(GROUP.1));
    let (gc, gr) = (x.div_euclid(w), y.div_euclid(h));
    (gc - 1..=gc + 1).any(|c| {
        (gr - 1..=gr + 1).any(|r| {
            let mut rng = Rng::new(u64::from(hash2(GROUPS, c, r)));
            let cx = c * w + rng.range(0, w);
            let cy = r * h + rng.range(0, h);
            let dx = i64::from(x - cx) * i64::from(GROUP_REACH.1);
            let dy = i64::from(y - cy) * i64::from(GROUP_REACH.0);
            let reach = i64::from(fx(GROUP_REACH.0)) * i64::from(GROUP_REACH.1);
            dx * dx + dy * dy < reach * reach
        })
    })
}

/// The island of the cell in column `c` of row `r`, if it has one.
pub fn isle(c: i32, r: i32) -> Option<Isle> {
    let mut rng = Rng::new(u64::from(hash2(CELLS, c, r)));
    let drawn = rng.below(100);
    let middle = (
        c * fx(CELL_W) + slide(r) + fx(CELL_W / 2),
        fx(ROW_0) + r * fx(CELL_H) + fx(CELL_H / 2),
    );
    let present = if grouped(middle) {
        PRESENT.0
    } else {
        PRESENT.1
    };
    if drawn >= present {
        return None;
    }
    let big = rng.below(BIG_ONE_IN) == 0;
    let (mut lobes, count) = shape(&mut rng, big);
    let (x0, y0, x1, y1) = extent(lobes.get(..count)?);
    let (w, h) = (x1 - x0, y1 - y0);
    let left = c * fx(CELL_W) + slide(r) + fx(MARGIN);
    let top = fx(ROW_0) + r * fx(CELL_H) + fx(MARGIN);
    let left = left + rng.range(0, fx(CELL_W - 2 * MARGIN) - w + 1);
    let top = top + rng.range(0, fx(CELL_H - 2 * MARGIN) - h + 1);
    let (hx0, hy0, hx1, hy1) = HOME;
    if left < fx(hx1) && left + w > fx(hx0) && top < fx(hy1) && top + h > fx(hy0) {
        return None;
    }
    for e in &mut lobes {
        e.cx += left - x0;
        e.cy += top - y0;
    }
    let reach = Ellipse {
        cx: left + w / 2,
        cy: top + h / 2,
        rx: w - w / 2,
        ry: h - h / 2,
    };
    Some(Isle {
        lobes,
        count,
        big,
        reach,
        seed: rng.next_u64(),
    })
}

/// The islands `shown` shows of the cells that the box from (`x0`, `y0`) to (`x1`, `y1`)
/// touches: every one that reaches into the box is among them.
pub fn around(shown: Shown, (x0, y0): (Fx, Fx), (x1, y1): (Fx, Fx)) -> impl Iterator<Item = Isle> {
    (row_of(y0)..=row_of(y1))
        .flat_map(move |r| {
            let col = move |x: Fx| (x - slide(r)).div_euclid(fx(CELL_W));
            (col(x0)..=col(x1)).filter_map(move |c| isle(c, r))
        })
        .filter(move |i| shown.shows(i))
}

/// The island under a point, for many points in a row: the last row's slide and the last
/// cell's island are kept.
pub struct Lookup {
    /// Which islands count.
    shown: Shown,
    /// The last row asked and its slide.
    row: Option<(i32, Fx)>,
    /// The last cell asked, and its island if it is shown.
    cell: Option<((i32, i32), Option<Isle>)>,
}

impl Lookup {
    /// A lookup of the islands `shown` shows.
    pub fn new(shown: Shown) -> Lookup {
        Lookup {
            shown,
            row: None,
            cell: None,
        }
    }

    /// The shown island of the cell the point is in: the only one that can cover it.
    pub fn at(&mut self, x: Fx, y: Fx) -> Option<&Isle> {
        if self.shown == Shown::NONE {
            return None;
        }
        let r = row_of(y);
        let slid = match self.row {
            Some((row, slid)) if row == r => slid,
            _ => {
                let slid = slide(r);
                self.row = Some((r, slid));
                slid
            }
        };
        let key = ((x - slid).div_euclid(fx(CELL_W)), r);
        if self.cell.is_none_or(|(k, _)| k != key) {
            let found = isle(key.0, key.1).filter(|i| self.shown.shows(i));
            self.cell = Some((key, found));
        }
        self.cell.as_ref().and_then(|(_, i)| i.as_ref())
    }
}
