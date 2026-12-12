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

const SYNC_BEGIN: &[u8] = b"\x1b[?2026h";
const SYNC_END: &[u8] = b"\x1b[?2026l";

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
    let write = if let Some(prev) = same {
        to_write(prev, next)
    } else {
        out.extend_from_slice(b"\x1b[0m\x1b[2J");
        vec![true; next.cells().len()]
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
    let lines = next.cells().chunks(width).zip(write.chunks(width));
    for (row, (cells, wanted)) in (0..).zip(lines) {
        let after = cells.iter().skip(1).map(Some).chain([None]);
        for (col, ((&cell, &w), after)) in (0..).zip(cells.iter().zip(wanted).zip(after)) {
            if w && pen.cell(col, row, cell) {
                written += 1;
                if matches!(cell, Cell::Glyph { .. }) && after == Some(&Cell::Covered) {
                    pen.at = None;
                }
            }
        }
    }
    if written == 0 && same.is_some() {
        out.truncate(start);
        return 0;
    }
    out.extend_from_slice(SYNC_END);
    written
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
    let mut written = 0;
    for &(col, row) in cells {
        if !plain(prev, col, row) || !plain(next, col, row) {
            out.truncate(start);
            return None;
        }
        let (old, new) = (prev.get(col, row), next.get(col, row));
        if let (true, Some(cell)) = (old != new, new)
            && pen.cell(u32::from(col), u32::from(row), cell)
        {
            written += 1;
        }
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

/// Which cells of `next` to write over a screen showing `prev` of the same size, by index.
///
/// kitty erases an enlarged character whole when any cell of its block is written, so a write
/// into an old block brings back every cell of that block, and a change anywhere in a new
/// block rewrites its `Scaled` cell, whose own write may land in further old blocks and paints
/// over any glyph inside its own.
fn to_write(prev: &Frame, next: &Frame) -> Vec<bool> {
    let (old, new) = (owners(prev), owners(next));
    let (prev_cells, next_cells) = (prev.cells(), next.cells());
    let mut write = vec![false; next_cells.len()];
    let mut erased = vec![false; next_cells.len()];
    let mut pending: Vec<usize> = (0..next_cells.len())
        .filter(|&i| prev_cells.get(i) != next_cells.get(i))
        .collect();
    while let Some(i) = pending.pop() {
        let own = (next_cells.get(i) != Some(&Cell::Covered)).then_some(i);
        let owner = new.get(i).copied().flatten();
        for t in own.into_iter().chain(owner) {
            if write.get(t) != Some(&false) {
                continue;
            }
            write[t] = true;
            for p in area(next, t) {
                // A glyph the frame put inside the block is painted over, so it is due again.
                pending.push(p);
                if let Some(o) = old.get(p).copied().flatten()
                    && erased.get(o) == Some(&false)
                {
                    erased[o] = true;
                    pending.extend(area(prev, o));
                }
            }
        }
    }
    write
}

/// For each index of `f`, the index of the `Scaled` cell whose block covers it, if any.
fn owners(f: &Frame) -> Vec<Option<usize>> {
    let mut owner = vec![None; f.cells().len()];
    for (i, cell) in f.cells().iter().enumerate() {
        if matches!(cell, Cell::Scaled { .. }) {
            for p in area(f, i) {
                owner[p] = Some(i);
            }
        }
    }
    owner
}

/// The indexes a write of cell `i` of `f` paints: its block, clipped to the frame, for a
/// `Scaled` cell, else just `i`.
fn area(f: &Frame, i: usize) -> impl Iterator<Item = usize> {
    let (cols, rows) = (usize::from(f.cols()), usize::from(f.rows()));
    let side = match f.cells().get(i) {
        Some(Cell::Scaled { scale, .. }) => usize::from(*scale),
        _ => 1,
    };
    let (row, col) = (i / cols.max(1), i % cols.max(1));
    (row..(row + side).min(rows))
        .flat_map(move |r| (col..(col + side).min(cols)).map(move |c| r * cols + c))
}

fn push_num(out: &mut Vec<u8>, n: u32) {
    if n >= 10 {
        push_num(out, n / 10);
    }
    out.push(b'0' + u8::try_from(n % 10).unwrap_or_default());
}

#[cfg(test)]
mod tests;
