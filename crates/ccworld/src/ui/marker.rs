//! The selection marker: four thin lantern-orange corner brackets round the selected ship (or
//! the lighthouse), centred on its body, that step inward and change colour once a second.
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

/// The first frame of each blink: a brighter orange, so the eye is called to the ship.
pub const FLARE: Rgb = Rgb::new(255, 180, 30);
/// The brackets at rest: a saturated, glowing orange that no sea, ice or lamp is.
pub const LIT: Rgb = Rgb::new(255, 145, 0);
/// The brackets in their inward phase: the same neon orange a little deeper, never a brown.
/// The step inward, not a fade to dark, is what makes the blink plain.
pub const DIM: Rgb = Rgb::new(255, 110, 0);
/// How long one frame of the animation lasts: the loop runs at 5 frames a second, so a
/// phase is a whole number of them, never a fade.
pub const FRAME_MS: u64 = 200;
/// Frames in one blink: 1 s, the rate of a text cursor and slow enough to follow from across a
/// room, fast enough to catch the eye in the corner of it.
pub const CYCLE_FRAMES: u64 = 5;
/// Frames of the cycle at the flare colour, the first of them.
pub const FLARE_FRAMES: u64 = 1;
/// Frames of the cycle, after the flare, at rest; the rest of the cycle is the inward phase.
pub const LIT_FRAMES: u64 = 2;

/// Pixels across a bracket's bar, per picture scale: one picture pixel, so the bracket is a
/// line and not a frame.
const BAR: i32 = 1;
/// The gap between the ship and a bracket's inner edge at rest, across and down, per scale.
const GAP: (i32, i32) = (3, 2);
/// How far the brackets step in towards the ship in the inward phase, per scale.
const STEP_IN: i32 = 1;
/// Coordinates are held to this many pixels either way, so that no sum of them overflows.
const FAR: i32 = 1 << 24;

/// The length of a bracket's arms, along the top and bottom and down the sides, per scale.
const ARM: (i32, i32) = (5, 4);

/// Where in its blink the brackets are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The first frame: the brighter orange, at rest.
    Flare,
    /// At rest, in the orange.
    Lit,
    /// A pixel nearer the ship, in the deeper orange.
    Dim,
}

impl Phase {
    /// The colour of the bars in this phase.
    #[must_use]
    pub fn colour(self) -> Rgb {
        match self {
            Phase::Flare => FLARE,
            Phase::Lit => LIT,
            Phase::Dim => DIM,
        }
    }
}

/// The phase of the blink `t_ms` into the animation: a flare frame, two frames at rest, two
/// stepped inward.
#[must_use]
pub fn phase(t_ms: u64) -> Phase {
    let frame = t_ms / FRAME_MS % CYCLE_FRAMES;
    if frame < FLARE_FRAMES {
        Phase::Flare
    } else if frame < FLARE_FRAMES + LIT_FRAMES {
        Phase::Lit
    } else {
        Phase::Dim
    }
}

/// The colour of the brackets `t_ms` into the animation.
#[must_use]
pub fn colour(t_ms: u64) -> Rgb {
    phase(t_ms).colour()
}

/// The four brackets round one box, as the outer box they sit on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marker {
    /// The outer box of the brackets at rest, in picture pixels, inclusive: the ship's box with
    /// the gap and the bar's width added on each side, so its middle is the ship's.
    pub outer: Rect,
    /// Pixels across a bar, as the picture is magnified.
    bar: i32,
    /// The arms' lengths along and across, in pixels.
    arm: (i32, i32),
    /// Pixels the brackets step in, in the inward phase.
    step: i32,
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
            step: STEP_IN * k,
        }
    }

    /// The outer box in `phase`: the same at rest, one step in on every side in the inward
    /// phase.
    #[must_use]
    pub fn outer_in(&self, phase: Phase) -> Rect {
        let s = if phase == Phase::Dim { self.step } else { 0 };
        // A box too small to step in stays as it is.
        let o = self.outer;
        if o.x1 - o.x0 < 2 * s + 2 * self.bar || o.y1 - o.y0 < 2 * s + 2 * self.bar {
            return o;
        }
        Rect {
            x0: o.x0 + s,
            y0: o.y0 + s,
            x1: o.x1 - s,
            y1: o.y1 - s,
        }
    }

    /// The eight bars of the brackets in `phase`, as inclusive boxes: along the top and bottom,
    /// then down each side.
    fn bars(&self, phase: Phase) -> [Rect; 8] {
        let (o, b, (ax, ay)) = (self.outer_in(phase), self.bar, self.arm);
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

    /// The label cells of `size` columns and rows, of `cell` pixels, that a bracket touches in
    /// either position, so that a label never moves as the brackets blink.
    #[must_use]
    pub fn cells(&self, cell: (i32, i32), size: (u16, u16)) -> Vec<(u16, u16)> {
        let (cw, ch) = (cell.0.max(1), cell.1.max(1));
        let mut out: Vec<(u16, u16)> = Vec::new();
        for b in self
            .bars(Phase::Lit)
            .into_iter()
            .chain(self.bars(Phase::Dim))
        {
            let (c0, c1) = (b.x0.div_euclid(cw), b.x1.div_euclid(cw));
            let (r0, r1) = (b.y0.div_euclid(ch), b.y1.div_euclid(ch));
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

    /// Paints the brackets of `phase` on `canvas`, in that phase's colour and place.
    pub fn paint(&self, canvas: &mut Canvas, phase: Phase) {
        self.paint_with(phase, |from, to, colour| canvas.rect(from, to, colour, 256));
    }

    /// Leaves the cell `at`, of `cell` pixels, two colours if a bar of `phase` touches it: the
    /// bar's, and the mean of its other pixels. A cell shows two colours, so a bar beside both
    /// a light and a dark pixel would otherwise be blended with one of them. Call it on the
    /// finished picture.
    pub fn settle_cell(&self, canvas: &mut Canvas, phase: Phase, cell: (i32, i32), at: (i32, i32)) {
        let bars = self.bars(phase);
        let pixels = || {
            (at.1 * cell.1..(at.1 + 1) * cell.1)
                .flat_map(move |y| (at.0 * cell.0..(at.0 + 1) * cell.0).map(move |x| (x, y)))
        };
        let on_bar = |&(x, y): &(i32, i32)| {
            bars.iter()
                .any(|b| (b.x0..=b.x1).contains(&x) && (b.y0..=b.y1).contains(&y))
        };
        if !pixels().any(|p| on_bar(&p)) {
            return;
        }
        let (mut sum, mut n) = ([0_u32; 3], 0);
        for (x, y) in pixels().filter(|p| !on_bar(p)) {
            if let Some(c) = canvas.get(x, y) {
                sum = [
                    sum[0] + u32::from(c.r),
                    sum[1] + u32::from(c.g),
                    sum[2] + u32::from(c.b),
                ];
                n += 1;
            }
        }
        // A cell that is all bar is one colour already.
        if n == 0 {
            return;
        }
        let [r, g, b] = sum.map(|s| u8::try_from((s + n / 2) / n).unwrap_or(u8::MAX));
        for (x, y) in pixels().filter(|p| !on_bar(p)) {
            canvas.set(x, y, Rgb::new(r, g, b));
        }
    }

    /// [`Marker::settle_cell`] on every cell of `cell` pixels that a bar of `phase` reaches.
    pub fn settle(&self, canvas: &mut Canvas, phase: Phase, cell: (i32, i32)) {
        for b in self.bars(phase) {
            for row in b.y0.div_euclid(cell.1)..=b.y1.div_euclid(cell.1) {
                for col in b.x0.div_euclid(cell.0)..=b.x1.div_euclid(cell.0) {
                    // Cells two bars share come round again, and are then left as they are.
                    self.settle_cell(canvas, phase, cell, (col, row));
                }
            }
        }
    }

    /// Hands `rect` the opaque rectangles, as (corner, corner, colour) with both corners
    /// inside, that [`Marker::paint`] paints for `phase`, in order.
    pub fn paint_with(&self, phase: Phase, mut rect: impl FnMut((i32, i32), (i32, i32), Rgb)) {
        for b in self.bars(phase) {
            rect((b.x0, b.y0), (b.x1, b.y1), phase.colour());
        }
    }
}
