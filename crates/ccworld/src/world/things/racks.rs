//! The fish racks, a bar of fish for each of the last hours, and what a scene keeps to change
//! those bars without painting the land again: every pixel a bar can reach, in the colour it
//! has under whatever is painted after the racks (docs/decisions/0186).
//!
//! Must not know: what the amounts measure, the clock, sessions, files, cells.

use ccworld_term::Rgb;

use super::{Ctx, paint_things_hung};
use crate::world::canvas::Canvas;
use crate::world::fixed::fx;
use crate::world::geo::{LandMask, SHADOW, SNOW, View};

#[cfg(test)]
mod tests;

/// The bars of the two racks of the fine view.
pub const BARS: usize = 16;
/// The bars of one rack.
const PER_RACK: usize = 8;

/// An amount for each bar, the oldest first; only how large each is beside the others counts.
/// The coarse view's one rack shows the last eight.
pub type Catch = [u64; BARS];

/// The length of each bar in pixels, numbered as a [`Catch`] is.
pub(in crate::world) type Heights = [i32; BARS];

/// One rack.
struct Rack {
    /// The left post.
    x0: i32,
    /// The row the posts stand on.
    yy: i32,
    /// Pixels from one bar to the next.
    step: i32,
    /// Pixels from one post to the next.
    span: i32,
    /// Rows from the posts' feet up to the rail; a bar hangs at most this many.
    depth: i32,
    /// The bar at its left end.
    first: usize,
}

impl Rack {
    /// The column of its bar `i`, counted from the left.
    fn column(&self, i: i32) -> i32 {
        self.x0 + 1 + i * self.step
    }

    /// The row the fish hang from.
    fn top(&self) -> i32 {
        self.yy - self.depth + 1
    }
}

/// The racks of `view`, the farther one first.
fn racks(view: &View) -> Vec<Rack> {
    let at = |wx, wy| view.to_screen(fx(wx), fx(wy));
    let rows = if view.k >= 2 {
        vec![(at(188, 81), 2, 9, 0), (at(187, 85), 2, 9, PER_RACK)]
    } else {
        vec![(at(187, 85), 1, 4, PER_RACK)]
    };
    let depth = view.len(fx(7), 3);
    rows.into_iter()
        .map(|((x0, yy), step, span, first)| Rack {
            x0,
            yy,
            step,
            span,
            depth,
            first,
        })
        .collect()
}

/// The length of every bar `view` shows for `catch`: its share of the largest amount shown,
/// in whole pixels of the rack's depth, the nearest, and at least one for any amount at all.
pub(in crate::world) fn heights(view: &View, catch: &Catch) -> Heights {
    let racks = racks(view);
    let shown = racks.iter().map(|r| r.first).min().unwrap_or(0);
    let most = catch.iter().skip(shown).copied().max().unwrap_or(0);
    let mut out = [0; BARS];
    for rack in &racks {
        for i in rack.first..rack.first + PER_RACK {
            if let Some((&amount, to)) = catch.get(i).zip(out.get_mut(i))
                && amount > 0
            {
                let depth = u128::from(rack.depth.unsigned_abs());
                let most = u128::from(most.max(1));
                let near = (u128::from(amount) * depth + most / 2) / most;
                *to = i32::try_from(near).unwrap_or(rack.depth).max(1);
            }
        }
    }
    out
}

/// Paints the racks, each bar as long as `heights` says.
pub(super) fn paint(c: &mut Canvas, ctx: &Ctx, heights: &Heights) {
    for (row, rack) in (0..).zip(racks(ctx.view)) {
        let Rack {
            x0,
            yy,
            span,
            depth,
            ..
        } = rack;
        if !ctx.mask.is_land(x0 + span, yy) {
            continue;
        }
        let right = x0 + 2 * span;
        c.hline(x0 + 2, right + 2, yy + 1, SHADOW, 115);
        for xx in [x0, x0 + span, right] {
            c.line((xx, yy - depth), (xx, yy), Rgb::new(86, 66, 48), 256);
        }
        c.hline(x0 - 1, right + 1, yy - depth, Rgb::new(112, 88, 62), 256);
        c.hline(x0 - 1, right + 1, yy - depth - 1, SNOW, 218);
        for (i, &len) in (0..).zip(heights.iter().skip(rack.first).take(PER_RACK)) {
            let fish = if (i + row) % 2 == 1 {
                Rgb::new(208, 180, 136)
            } else {
                Rgb::new(170, 142, 104)
            };
            if len > 0 {
                let bx = rack.column(i);
                c.line((bx, rack.top()), (bx, rack.top() + len - 1), fish, 256);
            }
        }
    }
}

/// One pixel a bar can cover.
#[derive(Clone, Copy, Debug)]
struct Fish {
    /// The bar, numbered as a [`Catch`] is.
    bar: usize,
    /// The shortest length that reaches this pixel.
    from: i32,
    /// Where it is.
    at: (i32, i32),
    /// What the picture shows there when the bar reaches it.
    colour: Rgb,
}

/// The bars of a scene whose standing things were painted with the racks empty.
#[derive(Debug)]
pub struct Hung {
    /// The camera.
    view: View,
    /// What the bars show.
    catch: Catch,
    /// The bars' lengths for `catch`.
    heights: Heights,
    /// Whether the lengths changed since [`Hung::take_changed`] last said.
    changed: bool,
    /// Every pixel any bar can cover.
    fish: Vec<Fish>,
}

impl Hung {
    /// The empty bars of `view`. Paints the standing things with every bar full on `scratch`,
    /// a canvas of the picture's size whose pixels are lost, to learn what each bar looks like
    /// under whatever stands in front of it.
    pub fn new(view: &View, mask: &LandMask, scratch: &mut Canvas) -> Hung {
        let racks = racks(view);
        let mut full = [0; BARS];
        for rack in &racks {
            for to in full.iter_mut().skip(rack.first).take(PER_RACK) {
                *to = rack.depth;
            }
        }
        paint_things_hung(scratch, view, mask, &full);
        let mut fish = Vec::new();
        for rack in racks.iter().filter(|r| mask.is_land(r.x0 + r.span, r.yy)) {
            for (i, bar) in (0..).zip(rack.first..rack.first + PER_RACK) {
                for below in 0..rack.depth {
                    let at = (rack.column(i), rack.top() + below);
                    if let Some(colour) = scratch.get(at.0, at.1) {
                        fish.push(Fish {
                            bar,
                            from: below + 1,
                            at,
                            colour,
                        });
                    }
                }
            }
        }
        Hung {
            view: *view,
            catch: [0; BARS],
            heights: [0; BARS],
            changed: false,
            fish,
        }
    }

    /// Has the bars show `catch`. Lengths are worked out only when `catch` is another one.
    pub fn show(&mut self, catch: &Catch) {
        if *catch == self.catch {
            return;
        }
        self.catch = *catch;
        let heights = heights(&self.view, catch);
        self.changed |= heights != self.heights;
        self.heights = heights;
    }

    /// What the bars show.
    #[cfg(test)]
    pub(crate) fn catch(&self) -> &Catch {
        &self.catch
    }

    /// Whether a length changed that no picture shows yet.
    #[cfg(test)]
    pub(crate) fn is_changed(&self) -> bool {
        self.changed
    }

    /// Whether a length changed since the last call.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Hangs the fish on `c`, which shows the standing things with the racks empty.
    pub fn hang(&self, c: &mut Canvas) {
        for f in &self.fish {
            if self.heights.get(f.bar).is_some_and(|&len| len >= f.from) {
                c.set(f.at.0, f.at.1, f.colour);
            }
        }
    }
}
