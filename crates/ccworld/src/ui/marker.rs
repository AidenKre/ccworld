//! The selection marker: four amber corner brackets round the selected ship (or the lighthouse),
//! centred on what is drawn of it, blinking between a vivid and a dim colour once a second.
//! The brackets are painted on the picture, in pixels, so they can be centred to the pixel; the
//! label cells they touch are reserved so that no text is laid over them.
//!
//! Must not know: sessions, files, terminal bytes, what the ship looks like.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use crate::ui::labels::TextGrid;
use crate::world::canvas::Canvas;
use crate::world::extent::Rect;

/// The bracket while it is lit: a saturated amber-yellow, clear of the sea, of the pale ice and
/// of the lit windows and lanterns, which are paler and less saturated.
pub const LIT: Rgb = Rgb::new(255, 204, 0);
/// The bracket while it is dim: still a warm orange that shows against the dark sea and the
/// ice, under a third of the lit one's brightness, so that the change is plain on either.
pub const DIM: Rgb = Rgb::new(120, 50, 0);
/// The dark under the bracket, so it reads on pale ice as well as on dark water.
const EDGE: Rgb = Rgb::new(4, 6, 12);
/// How much of the picture the dark edge hides, of 256.
const EDGE_ALPHA: u16 = 200;
/// How long one frame of the animation lasts: the loop runs at 5 frames a second, so a
/// phase is a whole number of them, never a fade.
pub const FRAME_MS: u64 = 200;
/// Frames in one blink: 1 s, the rate of a text cursor and slow enough to follow from across a
/// room, fast enough to catch the eye in the corner of it.
pub const CYCLE_FRAMES: u64 = 5;
/// Frames of the cycle in which the bracket is lit; the others it is dim. Lit longer than dim,
/// so a frame taken at random mostly shows the vivid colour.
pub const LIT_FRAMES: u64 = 3;

/// Pixels across a bracket's bar, per picture scale: one terminal cell wide at either zoom.
const BAR: i32 = 2;
/// The gap between the ship and a bracket's inner edge, per scale.
const GAP: (i32, i32) = (2, 1);
/// Coordinates are held to this many pixels either way, so that no sum of them overflows.
const FAR: i32 = 1 << 24;

/// The length of a bracket's arms, along the top and bottom and down the sides, per scale.
const ARM: (i32, i32) = (6, 5);

/// Whether the bracket is lit `t_ms` into the animation.
#[must_use]
pub fn is_lit(t_ms: u64) -> bool {
    t_ms / FRAME_MS % CYCLE_FRAMES < LIT_FRAMES
}

/// The colour of the brackets `t_ms` into the animation.
#[must_use]
pub fn colour(t_ms: u64) -> Rgb {
    if is_lit(t_ms) { LIT } else { DIM }
}

/// The four brackets round one box, as the outer box they sit on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marker {
    /// The outer box of the brackets, in picture pixels, inclusive: the ship's box with the gap
    /// and the bar's width added on each side, so its middle is the ship's.
    pub outer: Rect,
    /// Pixels across a bar, as the picture is magnified.
    bar: i32,
    /// The arms' lengths along and across, in pixels.
    arm: (i32, i32),
}

impl Marker {
    /// The brackets round `body` (picture pixels, inclusive), for a picture magnified `k`
    /// times. The brackets are held between pixel rows `rows.0` and `rows.1` so they never lie
    /// under the top bar, the keeper's answer or the panel; a side that would leave is held
    /// on the limit.
    #[must_use]
    pub fn round(body: Rect, k: i32, rows: (i32, i32)) -> Marker {
        let k = k.clamp(1, 16);
        let held = |v: i32| v.clamp(-FAR, FAR);
        let body = Rect {
            x0: held(body.x0),
            y0: held(body.y0),
            x1: held(body.x1),
            y1: held(body.y1),
        };
        let rows = (held(rows.0), held(rows.1));
        let bar = BAR * k;
        let (gx, gy) = (GAP.0 * k + bar, GAP.1 * k + bar);
        let outer = Rect {
            x0: body.x0 - gx,
            y0: (body.y0 - gy).max(rows.0),
            x1: body.x1 + gx,
            y1: (body.y1 + gy).min(rows.1),
        };
        // An arm is at most a third of its side, so the brackets of a small box or of the
        // narrow lighthouse stay apart and never read as a closed box.
        let across = (outer.x1 - outer.x0 + 1) / 3;
        let down = (outer.y1 - outer.y0 + 1) / 3;
        Marker {
            outer,
            bar,
            arm: (
                (ARM.0 * k).min(across).max(bar),
                (ARM.1 * k).min(down).max(bar),
            ),
        }
    }

    /// The eight bars, as inclusive boxes: along the top and bottom, then down each side.
    fn bars(&self) -> [Rect; 8] {
        let (o, b, (ax, ay)) = (self.outer, self.bar, self.arm);
        let rect = |x0, y0, x1, y1| Rect { x0, y0, x1, y1 };
        [
            rect(o.x0, o.y0, o.x0 + ax - 1, o.y0 + b - 1),
            rect(o.x1 - ax + 1, o.y0, o.x1, o.y0 + b - 1),
            rect(o.x0, o.y1 - b + 1, o.x0 + ax - 1, o.y1),
            rect(o.x1 - ax + 1, o.y1 - b + 1, o.x1, o.y1),
            rect(o.x0, o.y0, o.x0 + b - 1, o.y0 + ay - 1),
            rect(o.x1 - b + 1, o.y0, o.x1, o.y0 + ay - 1),
            rect(o.x0, o.y1 - ay + 1, o.x0 + b - 1, o.y1),
            rect(o.x1 - b + 1, o.y1 - ay + 1, o.x1, o.y1),
        ]
    }

    /// The box of everything painted, the dark edge included.
    #[must_use]
    pub fn painted(&self) -> Rect {
        let e = self.edge();
        Rect {
            x0: self.outer.x0 - e,
            y0: self.outer.y0 - e,
            x1: self.outer.x1 + e,
            y1: self.outer.y1 + e,
        }
    }

    /// Pixels the dark edge reaches past a bar: one per scale step.
    fn edge(&self) -> i32 {
        self.bar / BAR
    }

    /// The label cells of a grid of `size` columns and rows, of `cell` pixels, that any bracket or
    /// its edge touches.
    #[must_use]
    pub fn cells(&self, cell: (i32, i32), size: (u16, u16)) -> Vec<(u16, u16)> {
        let (cw, ch) = (cell.0.max(1), cell.1.max(1));
        let e = self.edge();
        let mut out: Vec<(u16, u16)> = Vec::new();
        for b in self.bars() {
            let (c0, c1) = ((b.x0 - e).div_euclid(cw), (b.x1 + e).div_euclid(cw));
            let (r0, r1) = ((b.y0 - e).div_euclid(ch), (b.y1 + e).div_euclid(ch));
            for row in r0.max(0)..=r1.min(i32::from(size.1) - 1) {
                for col in c0.max(0)..=c1.min(i32::from(size.0) - 1) {
                    let at = (
                        u16::try_from(col).unwrap_or(0),
                        u16::try_from(row).unwrap_or(0),
                    );
                    if !out.contains(&at) {
                        out.push(at);
                    }
                }
            }
        }
        out
    }

    /// Keeps the cells of the brackets free of text: nothing is written there afterwards.
    pub fn reserve(&self, grid: &mut TextGrid, cell: (i32, i32)) {
        for (col, row) in self.cells(cell, (grid.cols(), grid.rows())) {
            grid.reserve(col, row);
        }
    }

    /// Paints the brackets on `canvas` in `colour`, over a dark edge. The edge is the same
    /// at every phase; only the bars change.
    pub fn paint(&self, canvas: &mut Canvas, colour: Rgb) {
        let (bars, e) = (self.bars(), self.edge());
        for b in bars {
            canvas.rect((b.x0 - e, b.y0 - e), (b.x1 + e, b.y1 + e), EDGE, EDGE_ALPHA);
        }
        for b in bars {
            canvas.rect((b.x0, b.y0), (b.x1, b.y1), colour, 256);
        }
    }
}
