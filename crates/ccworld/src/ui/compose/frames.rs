//! The frame between two ticks that moves only the snow: what a whole compose leaves behind
//! for it, and how it redraws just the cells the flakes touched so that the result is, cell
//! for cell, what a whole compose gives with the snow at that moment (docs/decisions/0123).
//!
//! Must not know: what the labels say, which ships sail, terminal bytes.

use std::num::NonZeroU16;
use std::ops::Range;

use ccworld_term::{Cell, Frame, Rgb, Style};

use super::Composer;
use super::bars::Bars;
use crate::render::octant::{RowShades, TextCell, overlay_sampled_text};
use crate::text;
use crate::ui::marker::{Marker, Phase};
use crate::world::canvas::{Alpha, Canvas, Under};
use crate::world::pulse::PULSE_MS;

#[cfg(test)]
mod tests;

/// Pixels across a cell.
pub(super) const CELL_W: i32 = 2;
/// Pixels down a cell.
pub(super) const CELL_H: i32 = 4;

/// One blend over a rectangle of the picture, corners included, as the compose drew it over
/// the snow.
#[derive(Clone, Copy, Debug)]
pub(super) struct Op {
    from: (i32, i32),
    to: (i32, i32),
    colour: Rgb,
    alpha: Alpha,
}

/// The cells from the one holding `lo` to the one holding `hi`, of `cell` pixels each, kept to
/// the `count` there are.
fn span(lo: i32, hi: i32, cell: i32, count: usize) -> Range<usize> {
    let first = usize::try_from(lo.max(0) / cell).unwrap_or(0);
    let last = usize::try_from(hi.max(-1) / cell).unwrap_or(0);
    first.min(count)..(last + 1).min(count)
}

/// Draws rectangles over the picture and, while a snow frame may follow, notes each one and
/// keeps the pixels it is about to cover.
pub(super) struct Trace<'a>(Option<&'a mut Snowing>);

impl<'a> Trace<'a> {
    /// A trace that notes into `snowing`, or draws only, with `None`.
    pub(super) fn new(snowing: Option<&'a mut Snowing>) -> Trace<'a> {
        Trace(snowing)
    }

    /// Notes the brackets on the picture, which a snow frame settles again in the cells it
    /// redraws.
    pub(super) fn marked(&mut self, marker: Option<(Marker, Phase)>) {
        if let Some(snowing) = self.0.as_mut() {
            snowing.marker = marker;
        }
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
        if let Some(snowing) = self.0.as_mut() {
            let op = Op {
                from,
                to,
                colour,
                alpha,
            };
            let cols = span(from.0, to.0, CELL_W, snowing.across);
            for row in span(from.1, to.1, CELL_H, snowing.down) {
                for col in cols.clone() {
                    snowing.under.keep(canvas, col, row);
                }
            }
            snowing.ops.push(op);
        }
        canvas.rect(from, to, colour, alpha);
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
            if text::is_wide(t.ch) {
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

    /// The text cells that write any of `cells`, which rise, each once and in rising order.
    fn texts_in(&self, cells: &[usize]) -> Vec<usize> {
        let mut found = Vec::new();
        let mut at = 0;
        for &(cell, t) in &self.text {
            while at < cells.len() && cells[at] < cell {
                at += 1;
            }
            if cells.get(at) == Some(&cell) {
                found.push(t);
            }
        }
        found.sort_unstable();
        found.dedup();
        found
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
    /// Whether the compose records what it draws over the snow.
    kept: bool,
    /// Top band height when the bars were deferred to sampling, including without fast snow.
    deferred_bar: Option<NonZeroU16>,
    /// The window's cells across and down.
    across: usize,
    /// See `across`.
    down: usize,
    /// The pixels of the cells something was drawn over, as the snow left them: every other
    /// pixel of the picture is as the snow left it still.
    under: Under,
    /// One bit for each cell, set while a snow frame collects the cells its flakes touch;
    /// empty between snow frames.
    reached: Vec<u64>,
    /// What was drawn over the snow, in order.
    pub(super) ops: Vec<Op>,
    /// The brackets on the last frame and where in their blink they were.
    marker: Option<(Marker, Phase)>,
    /// The text of the last frame.
    cells: Vec<TextCell>,
    /// Looked up by a snow frame; built when it needs it.
    index: Option<Index>,
}

impl Snowing {
    /// Starts to keep what the compose about to draw over `canvas` means to leave for a snow
    /// frame at `at`, or stops keeping it when `keep` is false.
    pub(super) fn begin(&mut self, keep: bool, canvas: &Canvas, at: (u64, (u16, u16))) {
        self.live = false;
        self.ops.clear();
        self.index = None;
        // A picture that is not as wide as its cells could not be indexed by them.
        self.kept = keep && canvas.width() == i32::from(at.1.0) * CELL_W;
        if !self.kept {
            self.under = Under::default();
            return;
        }
        let rows = usize::try_from((canvas.height() + CELL_H - 1) / CELL_H).unwrap_or(0);
        self.across = usize::from(at.1.0);
        self.down = rows;
        self.under.begin(self.across, rows);
        let cells = self.across * rows;
        self.reached.clear();
        self.reached.resize(cells.div_ceil(64), 0);
        (self.at_ms, self.size) = at;
    }

    /// The text of the last whole compose, in row-major order; kept whether or not a snow
    /// frame may follow.
    pub(super) fn text(&self) -> &[TextCell] {
        &self.cells
    }

    /// Whether the compose is recording what it draws over the snow.
    pub(super) fn keeping(&self) -> bool {
        self.kept
    }

    /// Records deferred bars for snow frames and reports rows whose shade changed since the
    /// last whole compose, even if their underlying pixels did not.
    pub(super) fn bar_shades(
        &mut self,
        canvas: &mut Canvas,
        bars: Bars,
        size: (u16, u16),
        deferred: bool,
    ) -> Option<RowShades> {
        let next = deferred.then_some(bars.top);
        let previous = std::mem::replace(&mut self.deferred_bar, next);
        if previous != next {
            bars.mark_changes(canvas, size, previous, next);
        }
        deferred.then(|| bars.shades())
    }

    /// Ends the compose: a snow frame may follow unless a ring of light is out. The text of
    /// this compose, in `cells`, is kept and the text of the one before is handed back in its
    /// place, so the two buffers are reused and never reallocated.
    pub(super) fn finish(&mut self, cells: &mut Vec<TextCell>, ring: bool) {
        self.live = self.keeping() && !ring;
        self.under.seal();
        std::mem::swap(&mut self.cells, cells);
    }

    /// No snow frame may follow until the next whole compose.
    pub(super) fn stop(&mut self) {
        self.live = false;
    }
}

/// Sets the bit of `cell` in `bits`.
fn reach(bits: &mut [u64], cell: usize) {
    if let Some(word) = bits.get_mut(cell / 64) {
        *word |= 1 << (cell % 64);
    }
}

/// The cells whose bits are set in `bits`, in rising order, and clears them.
fn drain(bits: &mut [u64]) -> Vec<usize> {
    let mut cells = Vec::new();
    for (i, word) in bits.iter_mut().enumerate() {
        while *word != 0 {
            cells.push(i * 64 + word.trailing_zeros() as usize);
            *word &= *word - 1;
        }
    }
    cells
}

/// How long ago the ring of light was sent, given when `pressed` it was and the time `t_ms`
/// now, while it is still out.
pub(super) fn ring_age(pressed: Option<u64>, t_ms: u64) -> Option<u64> {
    let age = t_ms.saturating_sub(pressed?);
    (age < PULSE_MS).then_some(age)
}

impl Composer {
    /// Draws the frame `snow_ms` on the animation clock into `frame`, which holds the last
    /// whole compose or snow frame, changing only the cells in which a flake moved or changed
    /// strength, and returns those cells, `(col, row)` in row-major order. The result is what [`Composer::compose_snowed`]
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
        let Snowing { under, reached, .. } = snowing;
        let mut note = |x: i32, y: i32| reach(reached, cell_of(x, y));
        if !scene.drift_frame(under, snow_ms, &mut note) {
            reached.fill(0);
            snowing.live = false;
            return None;
        }
        snowing.at_ms = snow_ms;
        let hit = drain(reached);
        let down = usize::from(size.1);
        let shades = snowing
            .deferred_bar
            .map(|top| Bars::from_top(top, size.1).shades());
        let Snowing {
            under,
            ops,
            cells,
            index,
            marker,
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
            let kept = under.restore(canvas, col, row);
            for op in index.blends(cell).filter(|_| kept).map(|i| ops[i]) {
                let from = (op.from.0.max(corner.0), op.from.1.max(corner.1));
                let to = (
                    op.to.0.min(corner.0 + CELL_W - 1),
                    op.to.1.min(corner.1 + CELL_H - 1),
                );
                canvas.rect(from, to, op.colour, op.alpha);
            }
            if let Some((m, phase)) = marker {
                let place = (corner.0 / CELL_W, corner.1 / CELL_H);
                m.settle_cell(canvas, *phase, (CELL_W, CELL_H), place);
            }
            at.push((
                u16::try_from(col).unwrap_or(0),
                u16::try_from(row).unwrap_or(0),
            ));
        }
        let wrote = encoder.encode_sampled_cells(canvas, &at, shades, |col, row, (ch, fg, bg)| {
            let style = Style {
                fg,
                bg,
                bold: false,
            };
            frame.set(col, row, Cell::Glyph { ch, style });
        });
        if !wrote {
            // The next compose must compare against the pixels from before this drift.
            let _seen = canvas.take_changes();
            snowing.live = false;
            return None;
        }
        for t in index.texts_in(&hit) {
            overlay_sampled_text(frame, canvas, &cells[t..=t], shades);
        }
        Some(at)
    }
}
