//! Turns the previous and next `Frame` into bytes. A control character is never emitted; U+FFFD
//! stands in for it.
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
        at: None,
        style: None,
        out,
    };
    let mut written = 0;
    for row in 0..next.rows() {
        for col in 0..next.cols() {
            let i = usize::from(row) * usize::from(next.cols()) + usize::from(col);
            let wanted = write.get(i).copied().unwrap_or(false);
            if let (true, Some(cell)) = (wanted, next.get(col, row)) {
                written += usize::from(pen.cell(row, col, cell));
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

/// Appends the SGR sequence that selects `style`: bold or normal weight, then the foreground
/// and background as 24-bit colours.
pub fn sgr(style: Style, out: &mut Vec<u8>) {
    out.extend_from_slice(if style.bold { b"\x1b[1" } else { b"\x1b[22" });
    for (lead, c) in [(b";38;2;", style.fg), (b";48;2;", style.bg)] {
        out.extend_from_slice(lead);
        push_num(out, u32::from(c.r));
        out.push(b';');
        push_num(out, u32::from(c.g));
        out.push(b';');
        push_num(out, u32::from(c.b));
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

/// Writes cells while tracking the cursor and the last style sent.
struct Pen<'a> {
    caps: Caps,
    at: Option<(u16, u32)>,
    style: Option<Style>,
    out: &'a mut Vec<u8>,
}

impl Pen<'_> {
    /// Writes `cell` at (`col`, `row`); returns whether anything was written.
    fn cell(&mut self, row: u16, col: u16, cell: Cell) -> bool {
        let (ch, style, scale) = match cell {
            Cell::Glyph { ch, style } => (ch, style, None),
            Cell::Scaled { ch, scale, style } => (ch, style, Some(scale)),
            Cell::Covered => return false,
        };
        let col = u32::from(col);
        if self.at != Some((row, col)) {
            self.out.extend_from_slice(b"\x1b[");
            push_num(self.out, u32::from(row) + 1);
            self.out.push(b';');
            push_num(self.out, col + 1);
            self.out.push(b'H');
        }
        if self.style != Some(style) {
            sgr(style, self.out);
            self.style = Some(style);
        }
        let mut buf = [0; 4];
        let text = safe_char(ch).encode_utf8(&mut buf).as_bytes();
        // Without text sizing the terminal draws the plain char one cell wide, so the cursor
        // moves one cell, not `scale`.
        let width = if let Some(scale) = scale.filter(|_| self.caps.text_scale) {
            self.out.extend_from_slice(b"\x1b]66;s=");
            push_num(self.out, u32::from(scale));
            self.out.push(b';');
            self.out.extend_from_slice(text);
            self.out.push(0x07);
            u32::from(scale)
        } else {
            self.out.extend_from_slice(text);
            1
        };
        self.at = Some((row, col + width));
        true
    }
}

/// Which cells of `next` to write over a screen showing `prev` of the same size, by index.
///
/// kitty erases an enlarged character whole when any cell of its block is written, so a write
/// into an old block brings back every cell of that block, and a change anywhere in a new
/// block rewrites its `Scaled` cell, whose own write may land in further old blocks.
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
