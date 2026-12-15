//! Packs pixels into octant glyphs in the cells of a `Frame`, and lays label text over them.
//!
//! A cell shows 2 x 4 pixels in two colours: pixel i of cell (c, r) is at
//! (2c + i % 2, 4r + i / 2) and is bit i of the cell's pattern. Label text sits on a grid `k`
//! times coarser than the cells, each char enlarged to `k` x `k` cells over the picture under
//! it, averaged and darkened by half. Integers only (ADR 0003).
//!
//! Must not know: escape sequences, sessions, what the text says.

mod tables;
#[cfg(test)]
mod tests;

use ccworld_term::{Cell, Frame, Rgb, Style};

use crate::text;
use crate::world::canvas::{BLOCK_CELLS, Canvas, Changes, Seen};

/// Pixels across one cell.
const PW: i32 = 2;
/// Pixels down one cell.
const PH: i32 = 4;
/// Rounds of regrouping in `two_colours`; the groups of a 2 x 4 cell rarely move after two.
const ROUNDS: usize = 3;
/// Cells in a block of a canvas's changes, across.
const CELLS: usize = BLOCK_CELLS;
/// Cells in a block when every cell is worked out: a whole row, since a block of no more than
/// a row is one (a constant, so that the loop over the blocks is unrolled for each size).
const WHOLE_ROW: usize = usize::MAX;
/// [`PH`] as an index.
const PH_USIZE: usize = 4;

/// One char of label text at (`col`, `row`) on the label grid, which is `k` times coarser
/// than the cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextCell {
    /// Column on the label grid.
    pub col: u16,
    /// Row on the label grid.
    pub row: u16,
    /// The char, already cleaned.
    pub ch: char,
    /// Its colour.
    pub fg: Rgb,
    /// Whether it is bold.
    pub bold: bool,
}

/// The glyph that draws `pattern`, and whether fg and bg must be exchanged: with `true` the
/// glyph's foreground draws the complement of `pattern`. Every pattern gets its own pair.
pub fn octant_char(pattern: u8) -> (char, bool) {
    (
        tables::GLYPHS[usize::from(pattern)],
        tables::SWAPPED.contains(&pattern),
    )
}

/// Splits a cell's 8 pixels into two colour groups: (pattern, fg, bg), where bit i of the
/// pattern is set when pixel i belongs to fg, the group of the pixel farthest from the darkest
/// one, and each colour is its group's rounded mean. A cell of one colour gives (0, c, c).
pub fn two_colours(px: &[Rgb; 8]) -> (u8, Rgb, Rgb) {
    let mut lo = px
        .iter()
        .copied()
        .min_by_key(|&p| luma(p))
        .unwrap_or_default();
    let mut hi = px
        .iter()
        .copied()
        .max_by_key(|&p| dist(p, lo))
        .unwrap_or(lo);
    if hi == lo {
        return (0, lo, lo);
    }
    let mut bits = 0;
    for _ in 0..ROUNDS {
        let next = px
            .iter()
            .enumerate()
            .filter(|(_, p)| dist(**p, hi) < dist(**p, lo))
            .fold(0u8, |acc, (i, _)| acc | 1 << i);
        // The means depend only on the groups, so once they repeat every later round would too.
        if next == bits {
            break;
        }
        bits = next;
        hi = mean(px, bits, true);
        lo = mean(px, bits, false);
    }
    (bits, hi, lo)
}

/// Brightness in thousandths, with the Rec. 601 weights.
fn luma(c: Rgb) -> u32 {
    299 * u32::from(c.r) + 587 * u32::from(c.g) + 114 * u32::from(c.b)
}

/// Squared distance between two colours.
fn dist(a: Rgb, b: Rgb) -> u32 {
    let d = |x: u8, y: u8| u32::from(x.abs_diff(y)).pow(2);
    d(a.r, b.r) + d(a.g, b.g) + d(a.b, b.b)
}

/// The rounded mean of the pixels whose bit in `bits` is `set`; black when there are none.
fn mean(px: &[Rgb; 8], bits: u8, set: bool) -> Rgb {
    let mut n = 0u32;
    let mut sum = [0u32; 3];
    for (i, p) in px.iter().enumerate() {
        if (bits >> i & 1 == 1) == set {
            n += 1;
            sum[0] += u32::from(p.r);
            sum[1] += u32::from(p.g);
            sum[2] += u32::from(p.b);
        }
    }
    let ch = |s: u32| u8::try_from((s + n / 2) / n.max(1)).unwrap_or(u8::MAX);
    Rgb::new(ch(sum[0]), ch(sum[1]), ch(sum[2]))
}

/// Writes the canvas as `width / 2` x `height / 4` octant cells with its top-left cell at
/// (`col0`, `row0`), as a fresh [`Encoder`] does. Pixels short of a whole cell and cells past
/// the frame's edge are left out.
pub fn encode(canvas: &Canvas, frame: &mut Frame, col0: u16, row0: u16) {
    Encoder::default().encode(canvas, frame, col0, row0);
}

/// A glyph and its foreground and background.
type Drawing = (char, Rgb, Rgb);

/// A cell's drawing as the encoder keeps it: the pattern whose glyph it is, not the glyph, so
/// that a cell takes 7 bytes instead of 12.
#[derive(Clone, Copy, Debug, Default)]
struct Held {
    /// The pattern, an index into the glyph table; 0 is a space.
    pattern: u8,
    /// The foreground.
    fg: Rgb,
    /// The background.
    bg: Rgb,
}

impl Held {
    /// The glyph and colours to draw.
    fn shown(self) -> Drawing {
        (tables::GLYPHS[usize::from(self.pattern)], self.fg, self.bg)
    }

    /// Whether `other` draws the same: two patterns may share a glyph.
    fn draws_as(self, other: Held) -> bool {
        self.shown() == other.shown()
    }
}

/// Encodes canvases of one size frame after frame, remembering each cell's pixels and drawing
/// so that only cells whose pixels changed are worked out again.
#[derive(Debug, Default)]
pub struct Encoder {
    /// Width and height of the canvas the memory is for.
    size: (i32, i32),
    /// Each cell's pixels as last encoded, row-major; black at first.
    px: Vec<Key>,
    /// Each cell's drawing as last encoded, row-major; a black space at first.
    drawn: Vec<Held>,
    /// What the canvas last encoded with [`Encoder::encode_tracked`] said when its changes
    /// were taken; `None` when the memory is not known to be that canvas's.
    seen: Option<Seen>,
}

impl Encoder {
    /// Writes the canvas as [`encode`] describes. A cell shows its pixels as [`two_colours`]
    /// splits them. A cell whose pixels are those it had when last encoded keeps its glyph and
    /// colours, and so does one whose new split draws exactly as before. Otherwise of the two
    /// ways to draw a split, the glyph and its complement's with the colours exchanged, the one
    /// sharing more colours with the cell worked out before it is taken (the glyph's own on a
    /// tie), and a space takes that cell's foreground, so the terminal changes colour less
    /// often. A canvas of another size starts the memory again.
    pub fn encode(&mut self, canvas: &Canvas, frame: &mut Frame, col0: u16, row0: u16) {
        self.fit(canvas);
        self.seen = None;
        self.run::<WHOLE_ROW>(canvas, frame, (col0, row0), None, None);
    }

    /// [`Encoder::encode`] of a canvas that tracks its writes ([`Canvas::track`]): when this
    /// encoder took the changes of the canvas at its last frame and no other did since, only
    /// the blocks written since are worked out again and the rest keep their drawings, which
    /// is what `encode` gives. A frame that does not take the whole canvas, or a canvas that
    /// does not track, is encoded as `encode` does.
    pub fn encode_tracked(&mut self, canvas: &mut Canvas, frame: &mut Frame, col0: u16, row0: u16) {
        self.tracked(canvas, frame, (col0, row0), None);
    }

    /// [`Encoder::encode_tracked`] with the top-left cell at (0, 0), into a frame that holds
    /// what this encoder last gave it, through that, this or [`Encoder::encode_cells`], in
    /// every cell the canvas covers but those of `text`, the text laid over it since, in
    /// row-major order. Only the blocks of [`BLOCK_CELLS`] cells in which a cell now draws
    /// differently, or which hold a cell of `text`, are written, and the frame is left as if
    /// all had been. When the memory starts again here, or the canvas does not fit the frame,
    /// every block is written (docs/decisions/0155).
    pub fn encode_over(&mut self, canvas: &mut Canvas, frame: &mut Frame, text: &[TextCell]) {
        self.tracked(canvas, frame, (0, 0), Some(text));
    }

    /// [`Encoder::encode_tracked`], or with `text` [`Encoder::encode_over`].
    fn tracked(
        &mut self,
        canvas: &mut Canvas,
        frame: &mut Frame,
        at: (u16, u16),
        text: Option<&[TextCell]>,
    ) {
        let restarted = self.fit(canvas);
        let (across, down) = (self.across(), self.px.len() / self.across().max(1));
        let whole = at == (0, 0)
            && usize::from(frame.cols()) >= across
            && usize::from(frame.rows()) >= down;
        let changes = canvas.changes(self.seen).filter(|_| whole);
        let text = text.filter(|_| whole && !restarted);
        if changes.is_some() || text.is_some() {
            self.run::<CELLS>(canvas, frame, at, changes, text);
        } else {
            self.run::<WHOLE_ROW>(canvas, frame, at, None, None);
        }
        self.seen = canvas.take_changes().filter(|_| whole);
    }

    /// Cells across the canvas the memory is for.
    fn across(&self) -> usize {
        usize::try_from(self.size.0).unwrap_or(0) / 2
    }

    /// Starts the memory again when `canvas` is of another size; whether it did.
    fn fit(&mut self, canvas: &Canvas) -> bool {
        let size = (canvas.width(), canvas.height());
        let restart = self.size != size;
        if restart {
            let n = usize::try_from(size.0).unwrap_or(0) / 2
                * usize::try_from(size.1 / PH).unwrap_or(0);
            *self = Encoder {
                size,
                seen: None,
                px: vec![Key::default(); n],
                drawn: vec![Held::default(); n],
            };
        }
        restart
    }

    /// Encodes the cells of `canvas` into `frame` with the top-left cell at `at`; of the
    /// blocks of `N` cells only those `changes` names, or all of them without `changes`. With
    /// `text`, as [`Encoder::encode_over`] takes it, a block the frame still holds is not
    /// written.
    fn run<const N: usize>(
        &mut self,
        canvas: &Canvas,
        frame: &mut Frame,
        at: (u16, u16),
        changes: Option<Changes>,
        mut text: Option<&[TextCell]>,
    ) {
        let (col0, row0) = at;
        let w = usize::try_from(self.size.0).unwrap_or(0);
        let across = w / 2;
        let cols_on = usize::from(frame.cols().saturating_sub(col0));
        let rows_on = usize::from(frame.rows().saturating_sub(row0));
        let mut pen = None;
        // The 4 pixel rows of each row of cells are walked as slices: reaching each pixel by
        // its coordinates made this loop a third of a frame's cost.
        let bands = canvas.pixels().chunks_exact((w * 4).max(1));
        let memory = self.px.chunks_exact_mut(across.max(1));
        let memory = memory.zip(self.drawn.chunks_exact_mut(across.max(1)));
        for ((cell_row, band), (pxs, drawn)) in (0..).zip(bands).zip(memory).take(rows_on) {
            let row = row0.saturating_add(u16::try_from(cell_row).unwrap_or(u16::MAX));
            let (r0, rest) = band.split_at(w);
            let (r1, rest) = rest.split_at(w);
            let (r2, r3) = rest.split_at(w);
            let blocks = pxs.chunks_mut(N).zip(drawn.chunks_mut(N));
            for (block, (seen, drawn)) in blocks.enumerate() {
                let first = block * N;
                let left = cols_on.saturating_sub(first).min(seen.len());
                if left == 0 {
                    break;
                }
                let mut redrawn = false;
                if changes.is_none_or(|c| c.block(cell_row, block)) {
                    let at = 2 * first..2 * (first + left);
                    let lines = [
                        r0.get(at.clone()),
                        r1.get(at.clone()),
                        r2.get(at.clone()),
                        r3.get(at),
                    ];
                    if let [Some(a), Some(b), Some(e), Some(f)] = lines {
                        let pairs = pairs(a).zip(pairs(b)).zip(pairs(e).zip(pairs(f)));
                        for (((a, b), (e, f)), (seen, d)) in
                            pairs.zip(seen.iter_mut().zip(drawn.iter_mut()))
                        {
                            redrawn |= settle(seen, d, &mut pen, [a, b, e, f]);
                        }
                    }
                }
                if let Some(text) = text.as_mut() {
                    // The text is in row-major order, as the blocks are walked.
                    while let [t, rest @ ..] = *text
                        && (usize::from(t.row), usize::from(t.col)) < (cell_row, first)
                    {
                        *text = rest;
                    }
                    let covered = text.first().is_some_and(|t| {
                        usize::from(t.row) == cell_row
                            && usize::from(t.col) < first.saturating_add(N)
                    });
                    if !redrawn && !covered {
                        continue;
                    }
                }
                let col = col0.saturating_add(u16::try_from(first).unwrap_or(0));
                let glyphs = drawn.iter().take(left).map(|held| {
                    let (ch, fg, bg) = held.shown();
                    let style = Style {
                        fg,
                        bg,
                        bold: false,
                    };
                    (ch, style)
                });
                frame.set_glyphs(col, row, glyphs);
            }
        }
    }

    /// Works out only the cells named, `(col, row)` in row-major order without repeats, of a
    /// canvas that differs from the one last encoded in those cells alone, and hands `put` each
    /// with its drawing. What comes out is what [`Encoder::encode`] gives those cells: it
    /// takes the colours of the cell worked out before it as `encode` does, and every other
    /// cell is as it was. `false`, with nothing put, when the memory is not for a canvas of this
    /// size; cells past the canvas are left out.
    pub fn encode_cells(
        &mut self,
        canvas: &Canvas,
        cells: &[(u16, u16)],
        mut put: impl FnMut(u16, u16, Drawing),
    ) -> bool {
        let size = (canvas.width(), canvas.height());
        if self.size != size || self.px.is_empty() {
            return false;
        }
        let width = usize::try_from(size.0).unwrap_or(0);
        let across = width / 2;
        let down = usize::try_from(size.1 / PH).unwrap_or(0);
        let mut pen = None;
        for &(col, row) in cells {
            let (across_at, down_at) = (usize::from(col), usize::from(row));
            if across_at >= across || down_at >= down {
                continue;
            }
            let at = down_at * across + across_at;
            let top = down_at * PH_USIZE * width + across_at * 2;
            let two = |line: usize| -> Option<&[Rgb; 2]> {
                let start = top + line * width;
                canvas.pixels().get(start..start + 2)?.try_into().ok()
            };
            let [Some(a), Some(b), Some(e), Some(f)] = [two(0), two(1), two(2), two(3)] else {
                continue;
            };
            let (Some(seen), Some(drawing)) = (self.px.get_mut(at), self.drawn.get_mut(at)) else {
                continue;
            };
            settle(seen, drawing, &mut pen, [a, b, e, f]);
            put(col, row, drawing.shown());
        }
        true
    }
}

/// Works out the drawing of one cell whose four rows of two pixels are `rows`, unless they are
/// those `seen` holds; a drawing that changes becomes `pen`, the colours of the cell worked
/// out last. Returns whether the cell now draws differently.
fn settle(
    seen: &mut Key,
    drawing: &mut Held,
    pen: &mut Option<(Rgb, Rgb)>,
    rows: [&[Rgb; 2]; 4],
) -> bool {
    let key = rows.map(|two| bytes(*two));
    if *seen == key {
        return false;
    }
    let px: [Rgb; 8] = std::array::from_fn(|i| rows[i / 2][i % 2]);
    let new = choose(two_colours(&px), *pen, *drawing);
    let redrawn = !new.draws_as(*drawing);
    if redrawn {
        *pen = Some((new.fg, new.bg));
    }
    (*seen, *drawing) = (key, new);
    redrawn
}

/// The pixels of a row two by two, as the cells across it take them.
fn pairs(row: &[Rgb]) -> std::slice::Iter<'_, [Rgb; 2]> {
    row.as_chunks().0.iter()
}

/// A cell's pixels as bytes, four rows of two pixels: compared as one block of 24 bytes.
type Key = [[u8; 6]; 4];

/// Two pixels as bytes.
fn bytes(two: [Rgb; 2]) -> [u8; 6] {
    let [a, b] = two;
    [a.r, a.g, a.b, b.r, b.g, b.b]
}

/// The drawing of the split `(pattern, hi, lo)`: `old` when it is one of the two ways to draw
/// it, else the way sharing more of the colours `pen` holds, with a space in `pen`'s
/// foreground.
fn choose(split: (u8, Rgb, Rgb), pen: Option<(Rgb, Rgb)>, old: Held) -> Held {
    let (pattern, hi, lo) = split;
    let swapped = |p: u8| tables::SWAPPED.contains(&p);
    let glyph = |pattern: u8, fg, bg| Held { pattern, fg, bg };
    // Of a pattern and its complement at most one is swapped, so there is always a first way.
    let (first, second) = if swapped(pattern) {
        (glyph(!pattern, lo, hi), None)
    } else {
        (
            glyph(pattern, hi, lo),
            (!swapped(!pattern)).then(|| glyph(!pattern, lo, hi)),
        )
    };
    let score = |way: Held| {
        let fg = match pen {
            Some((pen_fg, _)) if way.shown().0 == ' ' => pen_fg,
            _ => way.fg,
        };
        let shared = pen.map_or(0, |(f, b)| u8::from(fg == f) + u8::from(way.bg == b));
        (shared, Held { fg, ..way })
    };
    let mut best = score(first);
    for way in std::iter::once(first).chain(second) {
        if old.draws_as(way) {
            return way;
        }
    }
    if let Some(way) = second {
        let (shared, drawing) = score(way);
        if shared > best.0 {
            best = (shared, drawing);
        }
    }
    best.1
}

/// The colour behind label cell (`col`, `row`): the mean of the `PW` x `PH` pixels under it,
/// halved and rounded. Only pixels on the canvas count; black when none are.
pub fn text_backing(canvas: &Canvas, col: u16, row: u16) -> Rgb {
    let span = |start: i64, len: i64, size: i32| {
        let end = (start + len).min(i64::from(size));
        start.min(end)..end
    };
    let mut n = 0u64;
    let mut sum = [0u64; 3];
    let (w, h) = (i64::from(PW), i64::from(PH));
    for y in span(i64::from(row) * h, h, canvas.height()) {
        for x in span(i64::from(col) * w, w, canvas.width()) {
            let at = (i32::try_from(x), i32::try_from(y));
            if let (Ok(x), Ok(y)) = at
                && let Some(p) = canvas.get(x, y)
            {
                n += 1;
                sum[0] += u64::from(p.r);
                sum[1] += u64::from(p.g);
                sum[2] += u64::from(p.b);
            }
        }
    }
    let ch = |s: u64| u8::try_from((s + n) / (2 * n).max(1)).unwrap_or(u8::MAX);
    Rgb::new(ch(sum[0]), ch(sum[1]), ch(sum[2]))
}

/// Writes each text cell over the picture, on its `text_backing`, at its own column and row.
/// A narrow char is a `Glyph`; a wide char is a `Glyph` with `Covered` to its right, and is left
/// out when it would start in the last column. Control chars are skipped.
pub fn overlay_text(frame: &mut Frame, canvas: &Canvas, cells: &[TextCell]) {
    for t in cells.iter().filter(|t| !t.ch.is_control()) {
        let style = Style {
            fg: t.fg,
            bg: text_backing(canvas, t.col, t.row),
            bold: t.bold,
        };
        if text::width(t.ch.encode_utf8(&mut [0; 4])) > 1 {
            // A wide char needs its right-hand cell, so the last column cannot hold one.
            if u32::from(t.col) + 1 < u32::from(frame.cols()) {
                frame.set(t.col, t.row, Cell::Glyph { ch: t.ch, style });
                frame.set(t.col + 1, t.row, Cell::Covered);
            }
        } else {
            frame.set(t.col, t.row, Cell::Glyph { ch: t.ch, style });
        }
    }
}
