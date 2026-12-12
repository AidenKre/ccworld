//! The frame between two ticks that moves only the snow: what a whole compose leaves behind
//! for it, and how it redraws just the cells the flakes touched so that the result is, cell
//! for cell, what a whole compose gives with the snow at that moment (docs/decisions/0123).
//!
//! Must not know: what the labels say, which ships sail, terminal bytes.

use std::ops::Range;

use ccworld_term::{Cell, Frame, Rgb, Style};

use super::Composer;
use crate::render::octant::{TextCell, overlay_text};
use crate::text;
use crate::world::canvas::{Alpha, Canvas};
use crate::world::pulse::PULSE_MS;

/// Pixels across a cell.
const CELL_W: i32 = 2;
/// Pixels down a cell.
const CELL_H: i32 = 4;

/// One blend over a rectangle of the picture, corners included, as the compose drew it over
/// the snow.
#[derive(Clone, Copy, Debug)]
pub(super) struct Op {
    from: (i32, i32),
    to: (i32, i32),
    colour: Rgb,
    alpha: Alpha,
}

/// Draws rectangles over the picture and, while a snow frame may follow, notes each one.
pub(super) struct Trace<'a>(Option<&'a mut Vec<Op>>);

impl<'a> Trace<'a> {
    /// A trace that notes into `ops`, or draws only, with `None`.
    pub(super) fn new(ops: Option<&'a mut Vec<Op>>) -> Trace<'a> {
        Trace(ops)
    }

    /// Blends `colour` over the rectangle with corners `corners`, ends included.
    pub(super) fn rect(
        &mut self,
        canvas: &mut Canvas,
        corners: ((i32, i32), (i32, i32)),
        colour: Rgb,
        alpha: Alpha,
    ) {
        let (from, to) = corners;
        canvas.rect(from, to, colour, alpha);
        if let Some(ops) = self.0.as_mut() {
            ops.push(Op {
                from,
                to,
                colour,
                alpha,
            });
        }
    }
}

/// What a snow frame looks up in the last whole compose: which blends reach a cell and which
/// text char sits on it. Built on the first snow frame after a compose, not for every tick.
#[derive(Debug)]
struct Index {
    /// (cell, op) for every blend that reaches the cell, by cell and then by drawing order.
    ops: Vec<(usize, usize)>,
    /// (cell, text cell) for every cell a char of text writes, narrow or wide, by cell.
    text: Vec<(usize, usize)>,
}

impl Index {
    /// The index of `ops` and `cells` in a picture `across` cells wide and `down` high.
    fn build(ops: &[Op], cells: &[TextCell], across: usize, down: usize) -> Index {
        let span = |lo: i32, hi: i32, cell: i32, count: usize| -> Range<usize> {
            let first = usize::try_from(lo.max(0) / cell).unwrap_or(0);
            let last = usize::try_from(hi.max(-1) / cell).unwrap_or(0);
            first.min(count)..(last + 1).min(count)
        };
        let mut reached = Vec::new();
        for (i, op) in ops.iter().enumerate() {
            if op.to.0 < 0 || op.to.1 < 0 || op.from.0 > op.to.0 || op.from.1 > op.to.1 {
                continue;
            }
            for row in span(op.from.1, op.to.1, CELL_H, down) {
                for col in span(op.from.0, op.to.0, CELL_W, across) {
                    reached.push((row * across + col, i));
                }
            }
        }
        reached.sort_unstable();
        let mut text = Vec::new();
        for (i, t) in cells.iter().enumerate().filter(|(_, t)| !t.ch.is_control()) {
            let at = usize::from(t.row) * across + usize::from(t.col);
            text.push((at, i));
            if text::width(t.ch.encode_utf8(&mut [0; 4])) > 1 {
                text.push((at + 1, i));
            }
        }
        text.sort_unstable();
        Index { ops: reached, text }
    }

    /// The blends reaching `cell`, in drawing order.
    fn blends(&self, cell: usize) -> impl Iterator<Item = usize> + '_ {
        let start = self.ops.partition_point(|&(c, _)| c < cell);
        self.ops[start..]
            .iter()
            .take_while(move |&&(c, _)| c == cell)
            .map(|&(_, op)| op)
    }

    /// The text cells that write `cell`.
    fn texts(&self, cell: usize) -> impl Iterator<Item = usize> + '_ {
        let start = self.text.partition_point(|&(c, _)| c < cell);
        self.text[start..]
            .iter()
            .take_while(move |&&(c, _)| c == cell)
            .map(|&(_, t)| t)
    }
}

/// What the last whole compose left for a snow frame to work from.
#[derive(Debug, Default)]
pub(super) struct Snowing {
    /// Whether a snow frame may follow: the last compose was of a window that fits, at a snow
    /// with a second layer, with no ring of light on it.
    live: bool,
    /// The window of the last compose, in cells.
    size: (u16, u16),
    /// The snow's moment in the last frame, on the animation clock.
    at_ms: u64,
    /// The picture after the snow and before anything drawn over it.
    snowed: Canvas,
    /// The pixels the snow painted in `snowed`, with what they held before.
    flaked: Vec<(i32, i32, Rgb)>,
    /// What was drawn over the snow, in order.
    pub(super) ops: Vec<Op>,
    /// The text of the last frame.
    cells: Vec<TextCell>,
    /// Looked up by a snow frame; built when it needs it.
    index: Option<Index>,
}

impl Snowing {
    /// Starts to keep what the compose about to draw over `canvas` means to leave for a snow
    /// frame, or stops keeping it when `keep` is false. `flaked` is what the snow just painted
    /// in `canvas`, at `at_ms`, in a window of `size` cells.
    pub(super) fn begin(
        &mut self,
        keep: bool,
        canvas: &Canvas,
        flaked: &[(i32, i32, Rgb)],
        at: (u64, (u16, u16)),
    ) {
        self.live = false;
        self.ops.clear();
        self.index = None;
        // A picture that is not as wide as its cells could not be indexed by them.
        let keep = keep && canvas.width() == i32::from(at.1.0) * CELL_W;
        if !keep {
            self.snowed = Canvas::default();
            self.flaked = Vec::new();
            return;
        }
        if !self.snowed.copy_from(canvas) {
            self.snowed = canvas.clone();
        }
        self.flaked.clear();
        self.flaked.extend_from_slice(flaked);
        (self.at_ms, self.size) = at;
    }

    /// Whether the compose is recording what it draws over the snow.
    pub(super) fn keeping(&self) -> bool {
        self.snowed.width() > 0
    }

    /// Ends the compose: a snow frame may follow unless a ring of light is out.
    pub(super) fn finish(&mut self, cells: Vec<TextCell>, ring: bool) {
        self.live = self.keeping() && !ring;
        self.cells = cells;
    }

    /// No snow frame may follow until the next whole compose.
    pub(super) fn stop(&mut self) {
        self.live = false;
    }
}

/// How long ago the ring of light was sent, given when `pressed` it was and the time `t_ms`
/// now, while it is still out.
pub(super) fn ring_age(pressed: Option<u64>, t_ms: u64) -> Option<u64> {
    let age = t_ms.saturating_sub(pressed?);
    (age < PULSE_MS).then_some(age)
}

impl Composer {
    /// Draws the frame `snow_ms` on the animation clock into `frame`, which holds the last
    /// whole compose or snow frame, changing only the cells the flakes touched, and returns
    /// those cells, `(col, row)` in row-major order. The result is what [`Composer::compose_snowed`]
    /// gives for the same inputs. The snow's moment never goes back: an earlier or equal one
    /// touches nothing. `None`, with `frame` untouched, when a whole compose has to be drawn:
    /// none came before at this size, the snow has no second layer, or a ring of light is out.
    pub fn snow_frame(&mut self, snow_ms: u64, frame: &mut Frame) -> Option<Vec<(u16, u16)>> {
        let size = (frame.cols(), frame.rows());
        let Composer {
            scene,
            encoder,
            snowing,
            snow,
            ..
        } = self;
        let (held, scene) = scene.as_mut()?;
        if !snow.is_fast() || !snowing.live || *held != size || snowing.size != size {
            return None;
        }
        if snow_ms <= snowing.at_ms {
            return Some(Vec::new());
        }
        let across = usize::from(size.0);
        let cell_of = |x: i32, y: i32| {
            let (col, row) = (x / CELL_W, y / CELL_H);
            usize::try_from(row * i32::from(size.0) + col).unwrap_or(0)
        };
        let mut hit = Vec::with_capacity(snowing.flaked.len() * 2);
        for &(x, y, was) in snowing.flaked.iter().rev() {
            snowing.snowed.set(x, y, was);
            hit.push(cell_of(x, y));
        }
        snowing.flaked.clear();
        if !scene.drift_onto(&mut snowing.snowed, snow_ms, &mut snowing.flaked) {
            snowing.live = false;
            return None;
        }
        snowing.at_ms = snow_ms;
        hit.extend(snowing.flaked.iter().map(|&(x, y, _)| cell_of(x, y)));
        hit.sort_unstable();
        hit.dedup();
        let down = usize::from(size.1);
        let Snowing {
            snowed,
            ops,
            cells,
            index,
            ..
        } = snowing;
        let index = index.get_or_insert_with(|| Index::build(ops, cells, across, down));
        let canvas = scene.frame_mut();
        let mut at = Vec::with_capacity(hit.len());
        for &cell in &hit {
            let (col, row) = (cell % across, cell / across);
            let corner = (
                i32::try_from(col).unwrap_or(0) * CELL_W,
                i32::try_from(row).unwrap_or(0) * CELL_H,
            );
            canvas.copy_block(snowed, corner, (CELL_W, CELL_H));
            for op in index.blends(cell).map(|i| ops[i]) {
                let from = (op.from.0.max(corner.0), op.from.1.max(corner.1));
                let to = (
                    op.to.0.min(corner.0 + CELL_W - 1),
                    op.to.1.min(corner.1 + CELL_H - 1),
                );
                canvas.rect(from, to, op.colour, op.alpha);
            }
            at.push((
                u16::try_from(col).unwrap_or(0),
                u16::try_from(row).unwrap_or(0),
            ));
        }
        let wrote = encoder.encode_cells(canvas, &at, |col, row, (ch, fg, bg)| {
            let style = Style {
                fg,
                bg,
                bold: false,
            };
            frame.set(col, row, Cell::Glyph { ch, style });
        });
        if !wrote {
            snowing.live = false;
            return None;
        }
        let mut texts: Vec<usize> = hit.iter().flat_map(|&cell| index.texts(cell)).collect();
        texts.sort_unstable();
        texts.dedup();
        for t in texts {
            overlay_text(frame, canvas, &cells[t..=t]);
        }
        Some(at)
    }
}
