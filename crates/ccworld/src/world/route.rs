//! Sea routes for ships: a grid of open-water cells built once, A* over it, string pulling,
//! and reading a position and heading at any fraction of a route. Pure and integer.
//!
//! Must not know: sessions, time, speed, drawing.

#[cfg(test)]
mod tests;
#[cfg(test)]
mod view_tests;

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use super::fixed::{Fx, ceil, floor, fx, hypot, round};
use super::geo::isles::{Lookup, Shown};
use super::geo::{SKERRIES, View, land_with};
use super::shore::{BREAKWATER, PIERS, WHARVES};

/// World x a ship sails in from or off to on the left in the 136 x 40 view; `sail_edges` gives
/// the edge of any other view.
pub const SAIL_EDGE_LEFT: Fx = fx(-160);
/// World x a ship sails in from or off to on the right in the 136 x 40 view; `sail_edges` gives
/// the edge of any other view.
pub const SAIL_EDGE_RIGHT: Fx = fx(432);
/// How far beyond the visible edge a ship sails in from or off to, in world units: past its
/// own length, so it is out of the picture before it vanishes.
const EDGE_MARGIN: i32 = 35;
/// How far the grid reaches beyond the visible edge, in world units: past the sail edges.
const GRID_MARGIN: i32 = 43;

/// The side of a grid cell.
const CELL: Fx = fx(4);
/// Offsets along a hull that must be off land: a hull is up to 34 units long.
const HULL: [i32; 5] = [-16, -8, 0, 8, 16];
/// Offsets above and below the waterline that must be off land.
const KEEL: Fx = fx(4);
/// The least distance from a cell's centre to a wharf, the breakwater, a pier or a skerry.
const CLEARANCE: Fx = fx(4);
/// A skerry's radius, as a disc round the middle of its width.
const SKERRY_R: Fx = fx(6);
/// The costs of a straight step and of a diagonal one (10 sqrt 2, rounded).
const STRAIGHT: u32 = 10;
const DIAGONAL: u32 = 14;
/// How far apart a line is sampled when testing it stays on open water.
const SAMPLE: Fx = fx(2);

/// A point on a route and which way a ship there faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoutePoint {
    /// World x.
    pub x: Fx,
    /// World y.
    pub y: Fx,
    /// Whether the ship sails toward smaller x.
    pub heading_left: bool,
}

/// A polyline over open water from one point to another, read by arc length.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    /// The corners, the exact endpoints first and last; consecutive corners differ.
    pts: Vec<(Fx, Fx)>,
    /// The distance along the route to each corner.
    cum: Vec<Fx>,
    /// Whether no path was found and this is the straight line.
    fallback: bool,
}

impl Route {
    /// A route through `pts` with repeated corners dropped.
    fn new(mut pts: Vec<(Fx, Fx)>, fallback: bool) -> Route {
        pts.dedup();
        let mut cum = vec![0];
        let mut walked = 0;
        for w in pts.windows(2) {
            walked += hypot(w[1].0 - w[0].0, w[1].1 - w[0].1);
            cum.push(walked);
        }
        Route { pts, cum, fallback }
    }

    /// The route's length in world units, rounded.
    pub fn len_units(&self) -> i32 {
        round(self.cum.last().copied().unwrap_or(0))
    }

    /// The point `permille` thousandths of the way along by arc length; past 1000 is the end.
    /// A ship on a vertical segment keeps the heading of the last segment that was not.
    pub fn at(&self, permille: u32) -> RoutePoint {
        let total = i64::from(self.cum.last().copied().unwrap_or(0));
        let target = total * i64::from(permille.min(1000)) / 1000;
        // A route to its own start has one corner: `end` is then 0, a segment of no length.
        let end = (1..self.pts.len())
            .find(|&i| i64::from(self.cum[i]) >= target)
            .unwrap_or(0);
        let start = end.saturating_sub(1);
        let (from, to) = (self.pts[start], self.pts[end]);
        let len = i64::from(self.cum[end] - self.cum[start]).max(1);
        let off = target - i64::from(self.cum[start]);
        let lerp = |p: Fx, q: Fx| p + Fx::try_from(i64::from(q - p) * off / len).unwrap_or(0);
        let heading_left = self.pts[..=end]
            .windows(2)
            .rev()
            .map(|w| w[1].0 - w[0].0)
            .find(|&dx| dx != 0)
            .is_some_and(|dx| dx < 0);
        let (x, y) = (lerp(from.0, to.0), lerp(from.1, to.1));
        RoutePoint { x, y, heading_left }
    }

    /// The corners, from the start to the end.
    pub fn points(&self) -> &[(Fx, Fx)] {
        &self.pts
    }

    /// Whether no path over open water was found, so this is the straight line.
    pub fn fallback(&self) -> bool {
        self.fallback
    }
}

/// The whole world units `view` shows from its left edge to its right edge, each end inside
/// the picture: at 136 x 40 they are -125 and 397.
fn visible_x(view: &View) -> (i32, i32) {
    let (left, right) = (view.to_world(0, 0).0, view.to_world(view.w, 0).0);
    (ceil(left), floor(right))
}

/// The column centre nearest the world x `x` on the lattice of the 136 x 40 grid (-168 plus
/// whole cells), not below it, or with `up` not above it.
fn lattice(x: i32, up: bool) -> Fx {
    let cell = CELL / fx(1);
    let n = (x + 168).div_euclid(cell) + i32::from(up && (x + 168).rem_euclid(cell) != 0);
    fx(-168 + n * cell)
}

/// The world x a ship sails in from or off to on the left and on the right in `view`: beyond
/// each visible edge, so a ship is out of the picture when it appears and when it is
/// forgotten. At 136 x 40 they are `SAIL_EDGE_LEFT` and `SAIL_EDGE_RIGHT`.
pub fn sail_edges(view: &View) -> (Fx, Fx) {
    let (left, right) = visible_x(view);
    (fx(left - EDGE_MARGIN), fx(right + EDGE_MARGIN))
}

/// Which cells of the sea a ship can lie in: built for one view and rebuilt when it changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeaGrid {
    /// Row by row from the top, whether each cell is open water.
    open: Vec<bool>,
    /// Cells a row.
    cols: i32,
    /// Rows.
    rows: i32,
    /// World x of the first column's centre.
    x0: Fx,
    /// World y of the first row's centre.
    y0: Fx,
}

impl Default for SeaGrid {
    fn default() -> SeaGrid {
        SeaGrid::new()
    }
}

impl SeaGrid {
    /// The grid of the 136 x 40 view: columns from -168 to 440.
    pub fn new() -> SeaGrid {
        SeaGrid::for_view(&View::new(1))
    }

    /// The grid over the sea rows of `view`, its columns from `GRID_MARGIN` units beyond the
    /// visible left edge to as far beyond the right one, so ships can sail in and off.
    pub fn for_view(view: &View) -> SeaGrid {
        let (left, right) = visible_x(view);
        // The columns lie on the lattice of the 136 x 40 grid, whatever the window, so the same
        // two places are joined by the same route in every window (a lattice moving with the
        // window's edge would bend routes a little whenever it is resized).
        let (x0, x1) = (
            lattice(left - GRID_MARGIN, false),
            lattice(right + GRID_MARGIN, true),
        );
        let y0 = view.to_world(0, view.hz + 2).1;
        let y1 = view.to_world(0, view.bottom - 2).1;
        let (cols, rows) = ((x1 - x0) / CELL + 1, (y1 - y0) / CELL + 1);
        let mut isles = Lookup::new(Shown::of(view));
        let open = (0..rows)
            .flat_map(|r| (0..cols).map(move |c| (x0 + c * CELL, y0 + r * CELL)))
            .map(|(x, y)| clear(&mut isles, x, y))
            .collect();
        SeaGrid {
            open,
            cols,
            rows,
            x0,
            y0,
        }
    }

    /// Whether the cell nearest the world point is open water; off the grid is not.
    pub fn open(&self, x: Fx, y: Fx) -> bool {
        let (c, r) = self.nearest_cell(x, y);
        self.on_grid(c, r).is_some_and(|i| self.open[i])
    }

    /// A route from `from` to `to` over open water, `from` and `to` exactly at its ends.
    pub fn route(&self, from: (Fx, Fx), to: (Fx, Fx)) -> Route {
        self.route_with(from, to, &mut |_| {})
    }

    /// `route`, calling `visit` with each cell A* expands.
    fn route_with(&self, from: (Fx, Fx), to: (Fx, Fx), visit: &mut dyn FnMut(usize)) -> Route {
        let ends = self.nearest_open(from).zip(self.nearest_open(to));
        let Some(cells) = ends.and_then(|(a, b)| self.search(a, b, visit)) else {
            return Route::new(vec![from, to], true);
        };
        let mut pts = vec![from];
        pts.extend(cells.iter().map(|&i| self.centre(i)));
        pts.push(to);
        Route::new(self.pull(&pts), false)
    }

    /// The (column, row) whose centre is nearest a world point, on the grid or not.
    fn nearest_cell(&self, x: Fx, y: Fx) -> (i32, i32) {
        let near = |v: Fx| (v + CELL / 2).div_euclid(CELL);
        (near(x - self.x0), near(y - self.y0))
    }

    /// The index of cell (`c`, `r`) if it is on the grid.
    fn on_grid(&self, c: i32, r: i32) -> Option<usize> {
        let inside = (0..self.cols).contains(&c) && (0..self.rows).contains(&r);
        inside.then(|| self.index(c, r))
    }

    /// The index of an on-grid cell.
    fn index(&self, c: i32, r: i32) -> usize {
        usize::try_from(r * self.cols + c).unwrap_or(0)
    }

    /// The (column, row) of cell `i`.
    fn col_row(&self, i: usize) -> (i32, i32) {
        let i = i32::try_from(i).unwrap_or(0);
        (i % self.cols, i / self.cols)
    }

    /// The centre of cell `i`.
    fn centre(&self, i: usize) -> (Fx, Fx) {
        let (c, r) = self.col_row(i);
        (self.x0 + c * CELL, self.y0 + r * CELL)
    }

    /// The on-grid cells round `i`, each with its (column, row) offset from `i`.
    fn around(&self, i: usize) -> impl Iterator<Item = (i32, i32, usize)> + '_ {
        let (c, r) = self.col_row(i);
        (-1..=1)
            .flat_map(|dr| (-1..=1).map(move |dc| (dc, dr)))
            .filter(|&d| d != (0, 0))
            .filter_map(move |(dc, dr)| self.on_grid(c + dc, r + dr).map(|j| (dc, dr, j)))
    }

    /// The open cells a step from `i`, with the step's cost. A diagonal step needs both
    /// cells beside it open, so a route never cuts the corner of a closed cell.
    fn neighbours(&self, i: usize) -> impl Iterator<Item = (usize, u32)> + '_ {
        let (c, r) = self.col_row(i);
        let free = move |dc, dr| self.on_grid(c + dc, r + dr).is_some_and(|j| self.open[j]);
        self.around(i).filter_map(move |(dc, dr, j)| {
            let straight = dc == 0 || dr == 0;
            let ok = self.open[j] && (straight || (free(dc, 0) && free(0, dr)));
            ok.then_some((j, if straight { STRAIGHT } else { DIAGONAL }))
        })
    }

    /// The open cell fewest steps from the cell nearest `p` (clamped onto the grid),
    /// by breadth-first search over all cells; `None` when no cell is open.
    fn nearest_open(&self, p: (Fx, Fx)) -> Option<usize> {
        let (c, r) = self.nearest_cell(p.0, p.1);
        let start = self.index(c.clamp(0, self.cols - 1), r.clamp(0, self.rows - 1));
        let mut seen = vec![false; self.open.len()];
        let mut queue = VecDeque::from([start]);
        seen[start] = true;
        while let Some(i) = queue.pop_front() {
            if self.open[i] {
                return Some(i);
            }
            for (_, _, j) in self.around(i) {
                if !std::mem::replace(&mut seen[j], true) {
                    queue.push_back(j);
                }
            }
        }
        None
    }

    /// The octile distance between two cells: never more than the true cost.
    fn estimate(&self, i: usize, j: usize) -> u32 {
        let ((ac, ar), (bc, br)) = (self.col_row(i), self.col_row(j));
        let (dx, dy) = (ac.abs_diff(bc), ar.abs_diff(br));
        STRAIGHT * dx.max(dy) + (DIAGONAL - STRAIGHT) * dx.min(dy)
    }

    /// A* from cell `from` to cell `to` over open cells, ties broken by the lower index;
    /// each cell is expanded at most once. The cells of the path, both ends included.
    fn search(&self, from: usize, to: usize, visit: &mut dyn FnMut(usize)) -> Option<Vec<usize>> {
        let n = self.open.len();
        let (mut cost, mut prev, mut done) =
            (vec![u32::MAX; n], vec![usize::MAX; n], vec![false; n]);
        let mut heap = BinaryHeap::from([Reverse((self.estimate(from, to), from))]);
        cost[from] = 0;
        while let Some(Reverse((_, i))) = heap.pop() {
            if std::mem::replace(&mut done[i], true) {
                continue;
            }
            visit(i);
            if i == to {
                let back = std::iter::successors(Some(to), |&c| (c != from).then(|| prev[c]));
                let mut path: Vec<usize> = back.collect();
                path.reverse();
                return Some(path);
            }
            for (j, step) in self.neighbours(i) {
                let c = cost[i] + step;
                if c < cost[j] {
                    cost[j] = c;
                    prev[j] = i;
                    heap.push(Reverse((c + self.estimate(j, to), j)));
                }
            }
        }
        None
    }

    /// Whether the straight line from `a` to `b` stays on open cells, sampled every
    /// `SAMPLE` units.
    fn clear_line(&self, a: (Fx, Fx), b: (Fx, Fx)) -> bool {
        let n = (hypot(b.0 - a.0, b.1 - a.1) / SAMPLE).max(1);
        (0..=n).all(|i| self.open(a.0 + (b.0 - a.0) * i / n, a.1 + (b.1 - a.1) * i / n))
    }

    /// `pts` with every corner dropped whose neighbours see each other over open water.
    fn pull(&self, pts: &[(Fx, Fx)]) -> Vec<(Fx, Fx)> {
        let mut out: Vec<(Fx, Fx)> = pts.iter().take(1).copied().collect();
        for (i, &p) in pts.iter().enumerate().skip(1) {
            let anchor = out.last().copied().unwrap_or(p);
            if !pts
                .get(i + 1)
                .is_some_and(|&next| self.clear_line(anchor, next))
            {
                out.push(p);
            }
        }
        out
    }
}

/// Whether a hull can lie at the world point in `view`: the point itself and the centre of the
/// cell of the view's grid nearest it are both clear. It implies `SeaGrid::for_view(view).open`
/// for a point on the grid, and is stricter by the first condition, without building the grid.
pub fn open_at(view: &View, x: Fx, y: Fx) -> bool {
    open_among(&mut Lookup::new(Shown::of(view)), view, x, y)
}

/// [`open_at`] with no island of the open water: what decides where the fishing slots lie,
/// which in turn decides the islands the view shows.
pub fn open_at_home(view: &View, x: Fx, y: Fx) -> bool {
    open_among(&mut Lookup::new(Shown::NONE), view, x, y)
}

/// [`open_at`] among the islands of `isles`.
fn open_among(isles: &mut Lookup, view: &View, x: Fx, y: Fx) -> bool {
    let y0 = view.to_world(0, view.hz + 2).1;
    let near = |v: Fx| (v + CELL / 2).div_euclid(CELL);
    let centre = (
        lattice(-168, false) + near(x - lattice(-168, false)) * CELL,
        y0 + near(y - y0) * CELL,
    );
    clear(isles, x, y) && clear(isles, centre.0, centre.1)
}

/// Whether a ship can lie with its waterline's middle at the point: no land along the hull
/// or just above and below it, and `CLEARANCE` from every one of the `works`.
fn clear(isles: &mut Lookup, x: Fx, y: Fx) -> bool {
    let mut dry = |x: Fx, y: Fx| land_with(isles, x, y).is_some();
    let hull = !HULL.iter().any(|&d| dry(x + fx(d), y));
    let keel = !dry(x, y - KEEL) && !dry(x, y + KEEL);
    let square = |v: Fx| i64::from(v) * i64::from(v);
    hull && keel && works().all(|(a, b, half)| dist2((x, y), a, b) >= square(CLEARANCE + half))
}

/// Everything at sea a ship keeps clear of, as segments with a half-width: the wharves, the
/// breakwater and the finger piers by their centre lines, and the skerries as discs (segments
/// of no length). A pier's own half-width is left out: with it the berth between the
/// breakwater and the middle pier is shut in.
fn works() -> impl Iterator<Item = ((Fx, Fx), (Fx, Fx), Fx)> {
    let wharves = WHARVES.iter().map(|&(x0, x1, y)| ((x0, y), (x1, y), 0));
    let mole = BREAKWATER.windows(2).map(|w| (w[0], w[1], 0));
    let piers = PIERS
        .iter()
        .map(|&(x, y0, y1, w)| ((x + fx(w) / 2, y0), (x + fx(w) / 2, y1), 0));
    let rocks = SKERRIES
        .iter()
        .map(|&(x, y, w)| ((x + w / 2, y), (x + w / 2, y), SKERRY_R));
    wharves.chain(mole).chain(piers).chain(rocks)
}

/// The squared distance from `p` to the segment from `a` to `b`.
fn dist2(p: (Fx, Fx), a: (Fx, Fx), b: (Fx, Fx)) -> i64 {
    let (px, py) = (i64::from(p.0 - a.0), i64::from(p.1 - a.1));
    let (dx, dy) = (i64::from(b.0 - a.0), i64::from(b.1 - a.1));
    let len2 = dx * dx + dy * dy;
    let t = (px * dx + py * dy).clamp(0, len2);
    // A segment of no length has `dx = dy = 0`, so `max(1)` leaves `p - a` as it is.
    let (ex, ey) = (px - dx * t / len2.max(1), py - dy * t / len2.max(1));
    ex * ex + ey * ey
}
