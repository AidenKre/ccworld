//! The islands of the open water beyond the 136 x 40 view: where each lies, its shape, its
//! ridge and its pines, all from the position alone. The world is cut into cells of
//! `CELL_W` by `CELL_H` units, each row of cells slid sideways by its own amount. An island is
//! drawn anywhere wholly inside its cell, and dropped if a higher ranked neighbour comes too
//! near, so a point asks its own cell and at most the cells round it, and the list of islands
//! never has to be held.
//!
//! Islands gather in loose groups with open water between them, and lie thicker the farther
//! they are from the harbour: a window shows more of them for its water the bigger it is,
//! while the water round the harbour stays open.
//!
//! A view shows the islands that lie wholly below its horizon and clear of its fishing slots
//! (`layout::fishing_slots`): one the horizon would cut, or one in a ship's way, is left out,
//! land and all. The slots never move for an island.
//!
//! Must not know: sessions, files, cells of the terminal, painting.

#[cfg(test)]
mod tests;

use std::cell::Cell;

use super::super::fixed::{Fx, floor, fx, hypot};
use super::super::layout::fishing_slots;
use super::super::rng::{Rng, hash2};
use super::super::ship::{Rig, hull_len};
use super::{COAST, CX, CY, Ellipse, View, clear_of, inside, wobble};

/// The seed of the rows' slides.
const SEED: u64 = 0x151E;
/// The seed of the cells' islands. It and `GROUPS` were picked for the counts in sight at the
/// common window sizes, which the tests hold.
const CELLS: u64 = SEED + 38_131;
/// The seed of the groups' centres.
const GROUPS: u64 = SEED + 38_013;
/// The width of a cell in world units.
const CELL_W: i32 = 200;
/// The height of a cell in world units.
const CELL_H: i32 = 120;
/// World y where row 0 starts.
const ROW_0: i32 = -90;
/// The least water between the coasts of two islands, in world units.
const APART: i32 = 60;
/// Cells whose answer to "is it crowded out" a `Lookup` keeps: more than lie across a window
/// of 4000 cells.
const KEPT: usize = 128;
/// Out of 100 cells near the middle of a group, how many hold an island, and how many away
/// from every group: beside the harbour, and far out from it.
const PRESENT_NEAR: (i32, i32) = (100, 10);
/// See `PRESENT_NEAR`.
const PRESENT_FAR: (i32, i32) = (100, 25);
/// How far from the harbour's middle the islands start to thicken, and where they are as
/// thick as they get, in world units, one across counting for 5/9 of one down, as a window
/// is that much wider than tall.
const THICKEN: (i32, i32) = (350, 800);
/// Groups are centred at most one to a square of this many world units.
const GROUP: (i32, i32) = (550, 380);
/// How far a group reaches from its centre beside the harbour, across and down, in world
/// units.
const GROUP_REACH: (i32, i32) = (240, 170);
/// How far a group reaches far out, in hundredths of `GROUP_REACH`.
const REACH_FAR: i32 = 150;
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

/// How far out the world point is, in hundredths: 0 by the harbour, 100 where the islands are
/// as thick as they get.
fn outward((x, y): (Fx, Fx)) -> i32 {
    let across = i64::from(floor(x - CX)) * 5 / 9;
    let down = i64::from(floor(y - CY));
    let far = i32::try_from((across * across + down * down).isqrt()).unwrap_or(i32::MAX);
    let (from, to) = THICKEN;
    (far.clamp(from, to) - from) * 100 / (to - from)
}

/// The number `out` hundredths of the way from `near` to `far`.
fn between(near: i32, far: i32, out: i32) -> i32 {
    near + (far - near) * out / 100
}

/// Out of 100 cells with their middle at the world point, how many hold an island: more in the
/// reach of a group, and more far out, where the groups also reach further.
fn present((x, y): (Fx, Fx)) -> u32 {
    let out = outward((x, y));
    let scale = between(100, REACH_FAR, out);
    let (rw, rh) = (GROUP_REACH.0 * scale / 100, GROUP_REACH.1 * scale / 100);
    let (w, h) = (fx(GROUP.0), fx(GROUP.1));
    let (gc, gr) = (x.div_euclid(w), y.div_euclid(h));
    let grouped = (gc - 1..=gc + 1).any(|c| {
        (gr - 1..=gr + 1).any(|r| {
            let mut rng = Rng::new(u64::from(hash2(GROUPS, c, r)));
            let cx = c * w + rng.range(0, w);
            let cy = r * h + rng.range(0, h);
            let dx = i64::from(x - cx) * i64::from(rh);
            let dy = i64::from(y - cy) * i64::from(rw);
            let reach = i64::from(fx(rw)) * i64::from(rh);
            dx * dx + dy * dy < reach * reach
        })
    });
    let of = |near: (i32, i32)| if grouped { near.0 } else { near.1 };
    between(of(PRESENT_NEAR), of(PRESENT_FAR), out).unsigned_abs()
}

/// The island of the cell in column `c` of row `r`, if it has one: the one drawn for the cell
/// unless a neighbour drawn with a higher rank lies nearer than `APART`.
pub fn isle(c: i32, r: i32) -> Option<Isle> {
    drawn(c, r).filter(|i| !crowded(i, (c, r)))
}

/// Whether an island drawn for another cell, of a higher rank, comes nearer `isle`, of `cell`,
/// than `APART`. A big one outranks a small one. A neighbour that is itself crowded out still
/// counts, so no cell has to ask further than its neighbours.
fn crowded(isle: &Isle, cell: (i32, i32)) -> bool {
    let b = isle.reach;
    let apart = fx(APART);
    let rank = |i: &Isle| (i.big, i.seed);
    (cell.1 - 1..=cell.1 + 1).any(|r| {
        let col = |x: Fx| (x - slide(r)).div_euclid(fx(CELL_W));
        (col(b.cx - b.rx - apart)..=col(b.cx + b.rx + apart)).any(|c| {
            (c, r) != cell
                && drawn(c, r).is_some_and(|other| {
                    let o = other.reach;
                    let dx = ((b.cx - o.cx).abs() - b.rx - o.rx).max(0);
                    let dy = ((b.cy - o.cy).abs() - b.ry - o.ry).max(0);
                    rank(&other) > rank(isle) && hypot(dx, dy) < apart
                })
        })
    })
}

/// The island drawn for the cell in column `c` of row `r`, wholly inside it, before the
/// neighbours have their say.
fn drawn(c: i32, r: i32) -> Option<Isle> {
    let mut rng = Rng::new(u64::from(hash2(CELLS, c, r)));
    let drawn = rng.below(100);
    let middle = (
        c * fx(CELL_W) + slide(r) + fx(CELL_W / 2),
        fx(ROW_0) + r * fx(CELL_H) + fx(CELL_H / 2),
    );
    if drawn >= present(middle) {
        return None;
    }
    let big = rng.below(BIG_ONE_IN) == 0;
    let (mut lobes, count) = shape(&mut rng, big);
    let (x0, y0, x1, y1) = extent(lobes.get(..count)?);
    let (w, h) = (x1 - x0, y1 - y0);
    let left = c * fx(CELL_W) + slide(r) + rng.range(0, fx(CELL_W) - w + 1);
    let top = fx(ROW_0) + r * fx(CELL_H) + rng.range(0, fx(CELL_H) - h + 1);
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

/// The island under a point, for many points in a row: the last row's slide, the last cell's
/// island and which cells are crowded out are kept.
pub struct Lookup {
    /// Which islands count.
    shown: Shown,
    /// The last row asked and its slide.
    row: Option<(i32, Fx)>,
    /// The last cell asked, and the island drawn for it if it would be shown.
    cell: Option<((i32, i32), Option<Isle>)>,
    /// For cells asked about, whether their island stands; a cell has one place here.
    stands: [Option<((i32, i32), bool)>; KEPT],
}

impl Lookup {
    /// A lookup of the islands `shown` shows.
    pub fn new(shown: Shown) -> Lookup {
        Lookup {
            shown,
            row: None,
            cell: None,
            stands: [None; KEPT],
        }
    }

    /// The shown island of the cell the point is in, the only one that can cover it, if the
    /// point is in its box.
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
            let found = drawn(key.0, key.1).filter(|i| self.shown.shows(i));
            self.cell = Some((key, found));
        }
        let (_, found) = self.cell.as_ref()?;
        let isle = found.as_ref()?;
        // Asking the neighbours costs far more than the box, so only a point in it asks.
        let reach = isle.reach;
        if (x - reach.cx).abs() > reach.rx || (y - reach.cy).abs() > reach.ry {
            return None;
        }
        let at =
            (i64::from(key.0) + 31 * i64::from(key.1)).rem_euclid(i64::try_from(KEPT).unwrap_or(1));
        let place = self.stands.get_mut(usize::try_from(at).unwrap_or(0))?;
        let stands = match *place {
            Some((cell, stands)) if cell == key => stands,
            _ => {
                let stands = !crowded(isle, key);
                *place = Some((key, stands));
                stands
            }
        };
        stands.then_some(isle)
    }
}
