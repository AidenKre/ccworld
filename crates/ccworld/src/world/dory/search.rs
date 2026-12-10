//! The search for a dory's way over open water: which points of a window round a ship a
//! drifting dory may lie at, which of them it can reach from the end of the hull, and the way
//! there pulled taut so it runs straight wherever open water allows.
//!
//! Must not know: ships, slots, a dory's trip, time.

use std::collections::VecDeque;

use super::super::geo::View;
use super::plan::drift_room;
use super::water::{Water, clear, clear_row};

/// Which points of a window a drifting dory may lie at, worked out once: the searches and
/// the straight rows ask the same points many times over.
pub(super) struct Open<'a> {
    /// The water the points are open on.
    water: &'a Water,
    /// The window: left, top, width, height.
    pub(super) window: (i32, i32, i32, i32),
    /// Whether each point of the window is open, row by row.
    pub(super) free: Vec<bool>,
}

impl<'a> Open<'a> {
    /// The open points of `window` on `water`.
    pub(super) fn new(view: &View, water: &'a Water, window: (i32, i32, i32, i32)) -> Open<'a> {
        let (wx, wy, ww, wh) = window;
        let room = drift_room(view);
        let open = (wy..wy + wh)
            .flat_map(|y| clear_row(view, water, y, wx..wx + ww, room))
            .collect();
        Open {
            water,
            window,
            free: open,
        }
    }

    /// Whether a dory with its drift may lie at `p`; a point off the window is asked afresh.
    pub(super) fn at(&self, view: &View, p: (i32, i32)) -> bool {
        match index(self.window, p) {
            Some(i) => self.free.get(i).copied().unwrap_or(false),
            None => clear(view, self.water, p, drift_room(view)),
        }
    }
}

/// The index of a point inside a window (left, top, width, height), row by row.
pub(super) fn index((wx, wy, ww, wh): (i32, i32, i32, i32), (x, y): (i32, i32)) -> Option<usize> {
    let inside = (wx..wx + ww).contains(&x) && (wy..wy + wh).contains(&y);
    inside
        .then(|| usize::try_from((y - wy) * ww + (x - wx)).ok())
        .flatten()
}

/// The steps of the search, in the order it takes them.
const NEIGHBOURS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// Which screen points a dory can reach from one start, by breadth-first steps over open water.
pub(super) struct Reach {
    /// The window searched: left, top, width, height.
    window: (i32, i32, i32, i32),
    /// For each point of the window, the index of the point it was reached from; the start
    /// points to itself and an unreached point holds `usize::MAX`.
    from: Vec<usize>,
    /// For each point of the window, how many steps it lies from the start.
    steps: Vec<u32>,
    /// Where the search began.
    pub(super) start: (i32, i32),
}

impl Reach {
    /// Every point of `window` reachable from `start`, which must itself be open.
    pub(super) fn new(open: &Open, start: (i32, i32)) -> Reach {
        let window = open.window;
        let n = usize::try_from(window.2 * window.3).unwrap_or(0);
        let mut reach = Reach {
            window,
            from: vec![usize::MAX; n],
            steps: vec![u32::MAX; n],
            start,
        };
        let Some(s) = reach.index(start) else {
            return reach;
        };
        reach.from[s] = s;
        reach.steps[s] = 0;
        // Indices and coordinates within the window: the search visits every open point of a
        // window round a ship, and this loop was most of a plan's cost.
        let (ww, wh) = (window.2, window.3);
        let mut queue = VecDeque::from([s]);
        while let Some(here) = queue.pop_front() {
            let Ok(at) = i32::try_from(here) else {
                continue;
            };
            let (col, row) = (at % ww, at / ww);
            let next = reach.steps[here] + 1;
            for (dx, dy) in NEIGHBOURS {
                let (nx, ny) = (col + dx, row + dy);
                if nx < 0 || ny < 0 || nx >= ww || ny >= wh {
                    continue;
                }
                let Ok(near) = usize::try_from(ny * ww + nx) else {
                    continue;
                };
                if reach.from[near] == usize::MAX && open.free.get(near).copied().unwrap_or(false) {
                    reach.from[near] = here;
                    reach.steps[near] = next;
                    queue.push_back(near);
                }
            }
        }
        reach
    }

    /// The index of a point inside the window.
    fn index(&self, p: (i32, i32)) -> Option<usize> {
        index(self.window, p)
    }

    /// How many steps `p` lies from the start, if it was reached.
    pub(super) fn steps_to(&self, p: (i32, i32)) -> Option<u32> {
        let i = self.index(p)?;
        self.steps.get(i).copied().filter(|&n| n != u32::MAX)
    }

    /// The point at an index of the window.
    fn point(&self, i: usize) -> (i32, i32) {
        let (wx, wy, ww, _) = self.window;
        let i = i32::try_from(i).unwrap_or(0);
        (wx + i % ww, wy + i / ww)
    }

    /// The way from the start to `to`, both ends included, if `to` was reached: the steps of
    /// the search pulled taut, so it runs straight wherever open water allows and is one straight
    /// row when `to` is in sight of the start, one pixel a step.
    pub(super) fn way(&self, view: &View, open: &Open, to: (i32, i32)) -> Option<Vec<(i32, i32)>> {
        let mut i = self.index(to)?;
        let mut back = vec![self.point(i)];
        while self.from.get(i).copied()? != i {
            i = self.from[i];
            back.push(self.point(i));
        }
        back.reverse();
        let seen = |a, b| line(a, b).all(|p| open.at(view, p));
        // From each corner, on to the farthest step of the search in sight of it.
        let mut corners = vec![back[0]];
        let mut k = 0;
        while k + 1 < back.len() {
            k = (k + 1..back.len())
                .rev()
                .find(|&n| seen(back[k], back[n]))
                .unwrap_or(k + 1);
            corners.push(back[k]);
        }
        let mut steps = vec![back[0]];
        for pair in corners.windows(2) {
            steps.extend(line(pair[0], pair[1]).skip(1));
        }
        Some(steps)
    }
}

/// The pixels of the straight row from `a` to `b`, one a step, both ends included.
pub(super) fn line(a: (i32, i32), b: (i32, i32)) -> impl Iterator<Item = (i32, i32)> {
    let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
    (0..=n).map(move |i| (a.0 + (b.0 - a.0) * i / n, a.1 + (b.1 - a.1) * i / n))
}
