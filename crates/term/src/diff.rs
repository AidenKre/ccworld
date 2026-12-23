//! Turns the previous and next `Frame` into bytes. A control character is never emitted; U+FFFD
//! stands in for it.
//!
//! A wide (two-cell) char is a `Glyph` at col c with `Covered` at c + 1, never in the last
//! col, and a `Scaled` cell's char is always narrow. Each glyph moves the tracked cursor one
//! cell, but after a glyph followed by `Covered` the cursor is unknown (two cells on, or one
//! when the frame breaks the rule), so the next write starts with an absolute move. A gap on
//! a row is skipped with a relative move, so a char the terminal draws wider than its frame
//! cells shifts the rest of that row, up to the next absolute move.
//!
//! Each frame starts with the cursor and style unknown: its first write moves absolutely and
//! sets every attribute, and later SGRs name only the attributes that change.
//!
//! Must not know: sessions, pixels.

use crate::Caps;
use crate::frame::{Cell, Frame, Style};
use plan::Plan;

mod order;
mod plan;

#[cfg(any(test, feature = "dev"))]
pub use order::{asked_reorder_window, parse_window, set_reorder_window};

/// Begins a synchronized update.
pub(crate) const SYNC_BEGIN: &[u8] = b"\x1b[?2026h";
/// Ends a synchronized update.
pub(crate) const SYNC_END: &[u8] = b"\x1b[?2026l";

/// Appends to `out` the bytes that turn the screen showing `prev` into one showing `next`, and
/// returns how many cells were written. With no `prev`, or one of another size, the screen is
/// cleared and every cell but `Covered` ones is painted. Otherwise only what changed is
/// written, plus every cell of an enlarged character the terminal would erase on the way:
/// when anything written lands inside an old or new block, that block is drawn again whole.
/// Updates are wrapped in a synchronized update; when nothing changed, `out` is left as it
/// was and 0 is returned. A control character in a cell is written as U+FFFD.
pub fn diff(prev: Option<&Frame>, next: &Frame, caps: Caps, out: &mut Vec<u8>) -> usize {
    let start = out.len();
    out.extend_from_slice(SYNC_BEGIN);
    let same_size = |p: &&Frame| (p.cols(), p.rows()) == (next.cols(), next.rows());
    let same = prev.filter(same_size);
    let plan = if let Some(prev) = same {
        Plan::of(prev, next)
    } else {
        out.extend_from_slice(b"\x1b[0m\x1b[2J");
        Plan::All
    };
    let mut pen = Pen {
        caps,
        cols: u32::from(next.cols()),
        rows: u32::from(next.rows()),
        at: None,
        style: None,
        out,
    };
    let mut written = 0;
    let width = usize::from(next.cols()).max(1);
    let mut row_cells = order::Row::new(next.words().len());
    for (y, row_words) in next.words().chunks(width).enumerate() {
        let first = y * width;
        if plan.row_is_unchanged(first, row_words.len(), next) {
            continue;
        }
        let row = u32::try_from(y).unwrap_or(u32::MAX);
        let at = (first, row_words.len(), row);
        written += write_row(
            &mut pen,
            &plan,
            next,
            &mut row_cells,
            at,
            0..row_words.len(),
        );
    }
    if written == 0 && same.is_some() {
        out.truncate(start);
        return 0;
    }
    out.extend_from_slice(SYNC_END);
    written
}

/// Writes the cells of one row that `plan` wants and whose offset in the row is among
/// `candidates`, which come in column order; `at` is the row's first cell index, its length and
/// its number. Returns how many were written.
fn write_row(
    pen: &mut Pen,
    plan: &Plan,
    next: &Frame,
    row_cells: &mut order::Row,
    at: (usize, usize, u32),
    candidates: impl Iterator<Item = usize> + Clone,
) -> usize {
    let (first, len, row) = at;
    if plan.keeps_order_free() && row_cells.gather(plan, next, (first, len), candidates.clone()) {
        return row_cells.write(pen, row);
    }
    let mut written = 0;
    for x in candidates {
        let i = first + x;
        let Some(cell) = next.cell_at(i).filter(|_| plan.wants(i, next)) else {
            continue;
        };
        let col = u32::try_from(x).unwrap_or(u32::MAX);
        if pen.cell(col, row, cell) {
            written += 1;
            let covered_after = x + 1 < len && next.cell_at(i + 1) == Some(Cell::Covered);
            if matches!(cell, Cell::Glyph { .. }) && covered_after {
                pen.at = None;
            }
        }
    }
    written
}

/// [`diff`] for a screen showing `prev` when `next` follows it (`Frame::follows`): the same
/// bytes, found from the cells `next` was written to since, without reading the rest. `None`,
/// with `out` as it was, when that is not safe to say: `next` does not follow `prev`, the
/// frames differ in size, or either holds an enlarged character.
pub fn diff_damaged(prev: &Frame, next: &Frame, caps: Caps, out: &mut Vec<u8>) -> Option<usize> {
    let same_size = (prev.cols(), prev.rows()) == (next.cols(), next.rows());
    if !same_size || prev.has_enlarged() || next.has_enlarged() || !next.follows(prev) {
        return None;
    }
    let start = out.len();
    out.extend_from_slice(SYNC_BEGIN);
    // Equal words are equal cells only while neither frame keeps a cell outside its word; a
    // marked cell that was rewritten to the same kept char has a new word and is filtered here.
    let plan = if prev.has_kept() || next.has_kept() {
        Plan::Differing(prev)
    } else {
        Plan::Changed(prev.words())
    };
    let mut pen = Pen {
        caps,
        cols: u32::from(next.cols()),
        rows: u32::from(next.rows()),
        at: None,
        style: None,
        out,
    };
    let width = usize::from(next.cols()).max(1);
    let mut row_cells = order::Row::new(next.words().len());
    let mut written = 0;
    let mut from = 0;
    while let Some(i) = next.damaged_from(from) {
        let first = i / width * width;
        from = first + width;
        let row = u32::try_from(first / width).unwrap_or(u32::MAX);
        let marked = std::iter::successors(Some(i), |&j| next.damaged_from(j + 1))
            .take_while(move |&j| j < from)
            .map(move |j| j - first);
        let at = (first, width, row);
        written += write_row(&mut pen, &plan, next, &mut row_cells, at, marked);
    }
    if written == 0 {
        out.truncate(start);
        return Some(0);
    }
    out.extend_from_slice(SYNC_END);
    Some(written)
}

/// [`diff`] for a screen showing `prev` when only `cells`, `(col, row)` in row-major order
/// without repeats, can differ in `next`: the same bytes, found without looking at the rest.
/// `None`, with `out` as it was, when that is not safe to say: the frames differ in size, or a
/// listed cell, as it was or is, is an enlarged or covered char or sits before a covered cell,
/// so that a write could reach cells that are not listed.
pub fn diff_cells(
    prev: &Frame,
    next: &Frame,
    cells: &[(u16, u16)],
    caps: Caps,
    out: &mut Vec<u8>,
) -> Option<usize> {
    if (prev.cols(), prev.rows()) != (next.cols(), next.rows()) {
        return None;
    }
    let start = out.len();
    out.extend_from_slice(SYNC_BEGIN);
    let mut pen = Pen {
        caps,
        cols: u32::from(next.cols()),
        rows: u32::from(next.rows()),
        at: None,
        style: None,
        out,
    };
    let plain = |f: &Frame, col: u16, row: u16| {
        matches!(f.get(col, row), Some(Cell::Glyph { .. }))
            && f.get(col.saturating_add(1), row) != Some(Cell::Covered)
    };
    if cells
        .iter()
        .any(|&(col, row)| !plain(prev, col, row) || !plain(next, col, row))
    {
        out.truncate(start);
        return None;
    }
    let mut written = 0;
    let mut row_cells = order::Row::new(next.words().len());
    for line in cells.chunk_by(|a, b| a.1 == b.1) {
        let Some(&(_, row)) = line.first() else {
            continue;
        };
        row_cells.gather_listed(prev, next, line);
        written += row_cells.write(&mut pen, u32::from(row));
    }
    if written == 0 {
        out.truncate(start);
        return Some(0);
    }
    out.extend_from_slice(SYNC_END);
    Some(written)
}

/// Appends the SGR sequence that selects `style`: bold or normal weight, then the foreground
/// and background as 24-bit colours.
pub fn sgr(style: Style, out: &mut Vec<u8>) {
    sgr_from(None, style, out);
}

/// Appends the SGR sequence that turns the terminal's style `from` into `style`, in the order
/// and form of [`sgr`] but with only the attributes that differ; with no `from`, all three.
/// `style` must differ from `from`, or the sequence is an empty SGR, which resets.
fn sgr_from(from: Option<Style>, style: Style, out: &mut Vec<u8>) {
    let mut sep: &[u8] = b"\x1b[";
    if from.map(|f| f.bold) != Some(style.bold) {
        out.extend_from_slice(sep);
        out.extend_from_slice(if style.bold { b"1" } else { b"22" });
        sep = b";";
    }
    let colours = [
        (b"38;2;", style.fg, from.map(|f| f.fg)),
        (b"48;2;", style.bg, from.map(|f| f.bg)),
    ];
    for (lead, c, was) in colours {
        if was != Some(c) {
            out.extend_from_slice(sep);
            out.extend_from_slice(lead);
            push_num(out, u32::from(c.r));
            out.push(b';');
            push_num(out, u32::from(c.g));
            out.push(b';');
            push_num(out, u32::from(c.b));
            sep = b";";
        }
    }
    out.push(b'm');
}

/// `ch`, or U+FFFD when `ch` is a control character (C0, DEL or C1), so that no text a cell
/// holds can start or end an escape sequence.
pub fn safe_char(ch: char) -> char {
    if ch.is_control() {
        char::REPLACEMENT_CHARACTER
    } else {
        ch
    }
}

/// Writes cells of a `cols` x `rows` frame while tracking the cursor, as (col, row), and the
/// last style sent.
struct Pen<'a> {
    caps: Caps,
    cols: u32,
    rows: u32,
    at: Option<(u32, u32)>,
    style: Option<Style>,
    out: &'a mut Vec<u8>,
}

impl Pen<'_> {
    /// Writes `cell` at (`col`, `row`); returns whether anything was written.
    fn cell(&mut self, col: u32, row: u32, cell: Cell) -> bool {
        let (ch, style, scale) = match cell {
            Cell::Glyph { ch, style } => (ch, style, None),
            Cell::Scaled { ch, scale, style } => (ch, style, Some(scale)),
            Cell::Covered => return false,
        };
        match self.at {
            Some(at) if at == (col, row) => {}
            // A relative move is shorter than an absolute one whenever it can be used.
            Some((from, r)) if r == row && from < col => {
                self.out.extend_from_slice(b"\x1b[");
                push_num(self.out, col - from);
                self.out.push(b'C');
            }
            _ => self.goto(col, row),
        }
        if self.style != Some(style) {
            sgr_from(self.style, style, self.out);
            self.style = Some(style);
        }
        let mut buf = [0; 4];
        let text = safe_char(ch).encode_utf8(&mut buf).as_bytes();
        if let (Some(scale), true) = (scale, self.caps.text_scale) {
            self.out.extend_from_slice(b"\x1b]66;s=");
            push_num(self.out, u32::from(scale));
            self.out.push(b';');
            self.out.extend_from_slice(text);
            self.out.push(0x07);
            self.at = Some((col + u32::from(scale), row));
        } else {
            // Without text sizing the char is drawn one cell wide, so spaces in its style
            // paint the rest of its block: the cells OSC 66 would have covered. The cursor
            // ends after the block's last row.
            let side = scale.map_or(1, u32::from);
            let span = side.min(self.cols.saturating_sub(col));
            self.out.extend_from_slice(text);
            self.spaces(span.saturating_sub(1));
            self.at = Some((col + span, row));
            for r in row + 1..(row + side).min(self.rows) {
                self.goto(col, r);
                self.spaces(span);
                self.at = Some((col + span, r));
            }
        }
        true
    }

    fn goto(&mut self, col: u32, row: u32) {
        self.out.extend_from_slice(b"\x1b[");
        push_num(self.out, row + 1);
        self.out.push(b';');
        push_num(self.out, col + 1);
        self.out.push(b'H');
    }

    fn spaces(&mut self, n: u32) {
        for _ in 0..n {
            self.out.push(b' ');
        }
    }
}

/// Appends `n` in decimal. The numbers of a cell's moves and colours are nearly all under 1000,
/// and are written with one check of the buffer's room instead of one for each digit.
fn push_num(out: &mut Vec<u8>, n: u32) {
    let digit = |d: u32| b'0' + u8::try_from(d % 10).unwrap_or_default();
    match n {
        0..=9 => out.push(digit(n)),
        10..=99 => out.extend_from_slice(&[digit(n / 10), digit(n)]),
        100..=999 => out.extend_from_slice(&[digit(n / 100), digit(n / 10), digit(n)]),
        _ => {
            push_num(out, n / 10);
            out.push(digit(n));
        }
    }
}

#[cfg(test)]
mod numbers;
#[cfg(test)]
mod tests;
