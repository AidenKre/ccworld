//! The fish rack on the north-east crest, a bar of fish for each of the last hours: where it
//! stands, how long each bar is, and the rack as pixels of the picture or, for a terminal that
//! lays pictures over its cells, as a picture of its own (docs/decisions/0186).
//!
//! Must not know: what the amounts measure, the clock, sessions, files, cells.

use std::sync::Arc;

use ccworld_term::Rgb;

use crate::world::canvas::Canvas;
use crate::world::cutout::cutout;
use crate::world::extent::Rect;
use crate::world::fleet_draw::Piece;
use crate::world::geo::{SHADOW, SNOW, View};

#[cfg(test)]
mod tests;

/// The bars of the rack.
pub const BARS: usize = 8;
/// The part of a [`Piece`]'s key that says it is the rack; the parts of a ship end below it.
const RACK: u32 = 5 << 28;

/// An amount for each bar, the oldest first; only how large each is beside the others counts.
pub type Catch = [u64; BARS];

/// The length of each bar in pixels, numbered as a [`Catch`] is.
type Heights = [i32; BARS];

/// Where the rack of a view stands.
#[derive(Clone, Copy, Debug)]
struct Place {
    /// The left post.
    x0: i32,
    /// The row the posts stand on.
    yy: i32,
    /// The view's scale, which every length of the rack is multiplied by.
    k: i32,
}

impl Place {
    /// Where the rack of `view` stands: up and to the right of the island's anchor, where no
    /// house or pine reaches it.
    fn of(view: &View) -> Place {
        let k = view.k;
        Place {
            x0: view.w / 2 + 9 * k,
            yy: view.anchor_y - 9 * k,
            k,
        }
    }

    /// The most pixels a bar hangs.
    fn depth(self) -> i32 {
        8 * self.k
    }

    /// Pixels from one post to the other.
    fn span(self) -> i32 {
        24 * self.k
    }
}

/// The length of every bar at `place` for `catch`: its share of the largest amount, in whole
/// pixels of the rack's depth, the nearest, and at least one for any amount at all.
fn heights(place: Place, catch: &Catch) -> Heights {
    let depth = place.depth();
    let most = u128::from(catch.iter().copied().max().unwrap_or(0).max(1));
    catch.map(|amount| {
        if amount == 0 {
            return 0;
        }
        let near = (u128::from(amount) * u128::from(depth.unsigned_abs()) + most / 2) / most;
        i32::try_from(near).unwrap_or(depth).max(1)
    })
}

/// Paints the rack at `place` with bars as long as `heights` says.
fn paint(c: &mut Canvas, place: Place, heights: &Heights) {
    let Place { x0, yy, k } = place;
    let (depth, right) = (place.depth(), x0 + place.span());
    c.hline(x0 + 2 * k, right + k, yy + 1, SHADOW, 115);
    for x in [x0, right] {
        c.line((x, yy - depth), (x, yy), Rgb::new(86, 66, 48), 256);
    }
    c.hline(x0, right, yy - depth, Rgb::new(112, 88, 62), 256);
    c.hline(x0, right, yy - depth - 1, SNOW, 218);
    for (i, &len) in (0..).zip(heights) {
        // Each bar is lit from the left, and neighbours differ so that two full ones part.
        let (body, side) = if i % 2 == 1 {
            (Rgb::new(232, 196, 134), Rgb::new(192, 150, 100))
        } else {
            (Rgb::new(196, 138, 88), Rgb::new(150, 100, 66))
        };
        if len > 0 {
            let left = x0 + 1 + i * 3 * k;
            let top = yy - depth + 1;
            for x in 0..2 * k {
                let colour = if x < k { body } else { side };
                c.line((left + x, top), (left + x, top + len - 1), colour, 256);
            }
        }
    }
}

/// The rack at `place` as a picture to lay over the cells; `None` if nothing of it is painted.
fn picture(place: Place, heights: &Heights) -> Option<Piece> {
    // The snow lies one row over the rail, and the shadow one row under the feet.
    let size = (place.span() + place.k + 1, place.depth() + 3);
    let local = Place {
        x0: 0,
        yy: place.depth() + 1,
        k: place.k,
    };
    let (picture, at) = cutout(size, &|c| paint(c, local, heights))?;
    Some(Piece {
        key: (0, RACK),
        at: (place.x0 + at.0, place.yy - local.yy + at.1),
        picture: Arc::new(picture),
        // Under every ship and dory.
        order: 0,
        foot: place.yy,
    })
}

/// The rack of a scene: what its bars show, and its picture while it is shown as one.
#[derive(Debug)]
pub struct Rack {
    /// Where it stands.
    place: Place,
    /// What the bars show.
    catch: Catch,
    /// The bars' lengths for `catch`.
    heights: Heights,
    /// The picture of the rack; `None` while it is painted into the cells.
    piece: Option<Piece>,
    /// Whether what it paints into the cells changed since [`Rack::take_changed`] last said.
    changed: bool,
}

impl Rack {
    /// The empty rack of `view`, painted into the cells.
    pub fn new(view: &View) -> Rack {
        Rack {
            place: Place::of(view),
            catch: [0; BARS],
            heights: [0; BARS],
            piece: None,
            changed: false,
        }
    }

    /// Has the bars show `catch`. The picture is made again only when a length in pixels is
    /// another one.
    pub fn show(&mut self, catch: &Catch) {
        if *catch == self.catch {
            return;
        }
        self.catch = *catch;
        let heights = heights(self.place, catch);
        if heights == self.heights {
            return;
        }
        self.heights = heights;
        if self.piece.is_some() {
            self.piece = picture(self.place, &self.heights);
        } else {
            self.changed = true;
        }
    }

    /// Makes the rack a picture of its own from now on, or has it painted into the cells.
    pub fn set_pictures(&mut self, on: bool) {
        if on == self.piece.is_some() {
            return;
        }
        self.piece = if on {
            picture(self.place, &self.heights)
        } else {
            None
        };
        self.changed = true;
    }

    /// The box of everything the rack paints, full or empty.
    pub fn reach(&self) -> Rect {
        let Place { x0, yy, k } = self.place;
        Rect {
            x0,
            y0: yy - self.place.depth() - 1,
            x1: x0 + self.place.span() + k,
            y1: yy + 1,
        }
    }

    /// The picture of the rack; `None` while it is painted into the cells.
    pub fn piece(&self) -> Option<&Piece> {
        self.piece.as_ref()
    }

    /// What the bars show.
    #[cfg(test)]
    pub(crate) fn catch(&self) -> &Catch {
        &self.catch
    }

    /// Whether what it paints into the cells changed since the last call.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Paints the rack on `c`, unless it is shown as a picture.
    pub fn lay(&self, c: &mut Canvas) {
        if self.piece.is_none() {
            paint(c, self.place, &self.heights);
        }
    }
}
