//! The label grid: one label per ship, placed so none overlap.
//!
//! Must not know: files, terminal bytes.

use super::text::{Seg, Tone};
use crate::text::width;

/// Columns of the smallest window the harbour is drawn in.
pub const MIN_COLS: u16 = 136;
/// Rows of the smallest window: row 0 is the top bar, the last three rows the panel.
pub const MIN_ROWS: u16 = 40;
/// First row a ship label may use.
const FIRST_ROW: i32 = 1;
/// Rows of the panel at the bottom of the grid.
pub const PANEL_ROWS: i32 = 3;
/// Rows under the last row a ship label may use: the panel's and one more.
const BOTTOM_ROWS: i32 = PANEL_ROWS + 1;
/// The marker stored in the cell a wide char covers.
pub const COVERED: char = '\0';
/// The marker of a cell kept free of text. It is a control char, so it is never drawn, and
/// nothing is written over it.
pub const RESERVED: char = '\u{1}';

/// A grid of text cells laid over the picture. A wide char fills its own cell and puts
/// [`COVERED`] in the next one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextGrid {
    /// Columns.
    cols: u16,
    /// Rows.
    rows: u16,
    /// Row-major cells; `None` is empty.
    cells: Vec<Option<(char, Tone)>>,
}

/// Cells a char occupies, 1 or 2.
fn char_width(ch: char) -> u16 {
    if width(ch.encode_utf8(&mut [0; 4])) == 2 {
        2
    } else {
        1
    }
}

impl TextGrid {
    /// An empty grid.
    #[must_use]
    pub fn new(cols: u16, rows: u16) -> TextGrid {
        TextGrid {
            cols,
            rows,
            cells: vec![None; usize::from(cols) * usize::from(rows)],
        }
    }

    /// Columns.
    #[must_use]
    pub fn cols(&self) -> u16 {
        self.cols
    }

    /// Rows.
    #[must_use]
    pub fn rows(&self) -> u16 {
        self.rows
    }

    /// The index of a cell, or `None` outside the grid.
    fn index(&self, col: u16, row: u16) -> Option<usize> {
        (col < self.cols && row < self.rows)
            .then(|| usize::from(row) * usize::from(self.cols) + usize::from(col))
    }

    /// The char and tone at a cell; `None` when empty or outside the grid.
    #[must_use]
    pub fn get(&self, col: u16, row: u16) -> Option<(char, Tone)> {
        self.index(col, row).and_then(|i| self.cells[i])
    }

    /// Keeps an empty cell free of text from now on: it counts as taken, is drawn as nothing,
    /// and is never written over. A cell that already holds text is left as it is. Used for the
    /// cells the selection marker lies on, which no label may cover.
    pub fn reserve(&mut self, col: u16, row: u16) {
        if let Some(i) = self.index(col, row).filter(|&i| self.cells[i].is_none()) {
            self.cells[i] = Some((RESERVED, Tone::Dim));
        }
    }

    /// Whether the cell is kept free of text.
    fn is_reserved(&self, col: u16, row: u16) -> bool {
        matches!(self.get(col, row), Some((RESERVED, _)))
    }

    /// Sets one cell, blanking the other half of any wide pair it breaks. A reserved cell stays
    /// as it is.
    fn set(&mut self, col: u16, row: u16, value: (char, Tone)) {
        let Some(i) = self.index(col, row) else {
            return;
        };
        if self.is_reserved(col, row) {
            return;
        }
        let partner = match self.cells[i] {
            Some((COVERED, _)) => col.checked_sub(1),
            Some((c, _)) if char_width(c) == 2 => Some(col + 1),
            _ => None,
        };
        if let Some(j) = partner.and_then(|p| self.index(p, row)) {
            self.cells[j] = Some((' ', Tone::Text));
        }
        self.cells[i] = Some(value);
    }

    /// Writes the segments from (`col`, `row`) and returns the column after the last cell
    /// written. Clips at the right edge without splitting a wide char (a space is drawn when only
    /// half of one fits); a row outside the grid writes nothing.
    pub fn put(&mut self, col: u16, row: u16, segs: &[Seg]) -> u16 {
        let mut at = col;
        for (text, tone) in segs {
            for ch in text.chars() {
                let w = char_width(ch);
                if at >= self.cols {
                    return self.cols;
                }
                if at + w > self.cols {
                    self.set(at, row, (' ', *tone));
                    return self.cols;
                }
                // The covered half would land on a reserved cell and be lost.
                let blocked = w == 2 && self.is_reserved(at + 1, row);
                self.set(at, row, if blocked { (' ', *tone) } else { (ch, *tone) });
                if blocked {
                    at += 1;
                    continue;
                }
                if w == 2 {
                    self.set(at + 1, row, (COVERED, *tone));
                }
                at += w;
            }
        }
        at
    }

    /// True when `len` cells from (`col`, `row`) are all empty; cells past the right edge are
    /// ignored and a row outside the grid is never free.
    #[must_use]
    pub fn is_free(&self, col: u16, row: u16, len: u16) -> bool {
        row < self.rows
            && (col..col.saturating_add(len)).all(|c| c >= self.cols || self.get(c, row).is_none())
    }

    /// Every occupied cell as (col, row, char, tone), row by row. The cell a wide char covers
    /// is listed with the char [`COVERED`].
    #[must_use]
    pub fn cells(&self) -> Vec<(u16, u16, char, Tone)> {
        let mut out = Vec::new();
        for row in 0..self.rows {
            for col in 0..self.cols {
                if let Some((ch, tone)) = self.get(col, row) {
                    out.push((col, row, ch, tone));
                }
            }
        }
        out
    }
}

/// Where a ship sits in the picture, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelBox {
    /// Left edge of the hull.
    pub x0: i32,
    /// Top of the ship.
    pub top: i32,
    /// Right edge of the hull.
    pub x1: i32,
    /// Waterline row in pixels.
    pub waterline: i32,
    /// Put the label above the ship instead of below it.
    pub above: bool,
}

/// How far a label may go in a grid: its columns and the last row a label may use.
#[derive(Clone, Copy)]
struct Room {
    /// Columns of the grid.
    cols: i32,
    /// The last row a ship label may use.
    last_row: i32,
}

impl Room {
    /// The room `grid` gives. A grid too short for any label gives the first row only.
    fn of(grid: &TextGrid) -> Room {
        Room {
            cols: i32::from(grid.cols()),
            last_row: (i32::from(grid.rows()) - BOTTOM_ROWS).max(FIRST_ROW),
        }
    }
}

/// A cell index from a pixel-derived number: at least 0, at most `u16::MAX`.
fn to_u16(v: i32) -> u16 {
    u16::try_from(v.max(0)).unwrap_or(u16::MAX)
}

/// The column a label of `len` cells starts at beside its hull, and the row it would like.
fn anchor(b: &LabelBox, len: u16, cell: (i32, i32), room: Room) -> (u16, i32) {
    let max_col = (room.cols - i32::from(len) - 1).max(0);
    let col = to_u16((b.x0 / cell.0).saturating_add(1).clamp(0, max_col));
    let base = if b.above {
        (b.top / cell.1).saturating_sub(1)
    } else {
        (b.waterline / cell.1).saturating_add(1)
    }
    .clamp(FIRST_ROW, room.last_row);
    (col, base)
}

/// Whether `len` cells from (`col`, `row`) cover no pixel of any box in `ships`.
fn clear_of(ships: &[LabelBox], (col, row): (u16, u16), len: u16, cell: (i32, i32)) -> bool {
    let x0 = i32::from(col) * cell.0;
    let x1 = (i32::from(col) + i32::from(len)) * cell.0 - 1;
    let y0 = i32::from(row) * cell.1;
    let y1 = y0 + cell.1 - 1;
    !ships
        .iter()
        .any(|s| x0 <= s.x1 && s.x0 <= x1 && y0 <= s.waterline && s.top <= y1)
}

/// How a label looks for its spot: the ships it must not cover, how many columns it may slide,
/// whether it ends just before the box, and whether it flips to the other side of the hull.
type How<'a> = (&'a [LabelBox], i32, bool, bool);

/// The row just past the other side of `b`'s hull from its wished one, or `None` unless both
/// that row and the wished one lie inside `room`: a label whose wished row the grid's edge
/// moved is no longer beside its ship, and neither would its flip be.
fn flip_row(b: &LabelBox, cell: (i32, i32), room: Room) -> Option<i32> {
    let below = (b.waterline / cell.1).saturating_add(1);
    let above = (b.top / cell.1).saturating_sub(1);
    let (wished, other) = if b.above {
        (above, below)
    } else {
        (below, above)
    };
    let inside = |r: i32| (FIRST_ROW..=room.last_row).contains(&r);
    (inside(wished) && inside(other)).then_some(other)
}

/// The nearest row to the wished one where `segs` fits with an empty cell on each side and
/// covers none of the ships in `avoid`, as (col, row), or `None` when every row around is taken.
/// With `flip` it tries only the row just past the other side of the hull (see [`flip_row`]),
/// so the label stays beside its ship rather than drift from it.
/// Within a row the label may start up to `slide` columns right or left of its usual one,
/// which with `west` is the one that ends just before the box.
fn free_spot(
    grid: &TextGrid,
    b: &LabelBox,
    segs: &[Seg],
    cell: (i32, i32),
    (avoid, slide, west, flip): How<'_>,
) -> Option<(u16, u16)> {
    let len = u16::try_from(segs.iter().map(|(t, _)| width(t)).sum::<usize>()).unwrap_or(u16::MAX);
    let room = Room::of(grid);
    let (col, base) = anchor(b, len, cell, room);
    let rows: Vec<i32> = if flip {
        flip_row(b, cell, room).into_iter().collect()
    } else {
        [0, 1, -1, 2, -2, 3, -3].map(|d| base + d).to_vec()
    };
    let col = if west {
        to_u16(b.x0 / cell.0 - i32::from(len))
    } else {
        col
    };
    let max_col = (room.cols - i32::from(len) - 1).max(0);
    let cols = move || {
        std::iter::once(0)
            .chain((1..=slide).flat_map(|d| [d, -d]))
            .map(move |d| to_u16((i32::from(col) + d).min(max_col)))
    };
    rows.into_iter()
        .filter(|r| (FIRST_ROW..=room.last_row).contains(r))
        .map(to_u16)
        .flat_map(|r| cols().map(move |c| (c, r)))
        .find(|&(c, r)| {
            grid.is_free(c.saturating_sub(1), r, len.saturating_add(2))
                && clear_of(avoid, (c, r), len, cell)
        })
}

/// A label without what may be left off: the segments before its first `Dim` separator.
fn core(segs: &[Seg]) -> &[Seg] {
    let end = segs.iter().position(|(_, tone)| *tone == Tone::Dim);
    &segs[..end.unwrap_or(segs.len())]
}

/// 0 for a label whose figure is in the alert tone (blocked), 1 for danger (error), 2 for the
/// rest: the order in which labels are placed after the kept one, so state text worth reading
/// is the last to be cut.
fn urgency(segs: &[Seg]) -> u8 {
    match core(segs).last().map(|(_, tone)| *tone) {
        Some(Tone::Alert) => 0,
        Some(Tone::Danger) => 1,
        _ => 2,
    }
}

/// Where each label went, in input order.
type Placed = Vec<Option<(u16, u16)>>;

/// What one pass over the labels works from.
struct Fleet<'a> {
    boxes: &'a [LabelBox],
    labels: &'a [Vec<Seg>],
    cell: (i32, i32),
    /// The labels in the order they are placed.
    order: Vec<usize>,
    /// The label that is never left out.
    keep: Option<usize>,
    /// Which ships are under way; a ship past the end is not.
    sailing: &'a [bool],
    /// The label of a box much narrower than a hull.
    narrow: Option<usize>,
}

impl Fleet<'_> {
    /// Writes the labels, whole where `whole` says so and as their core elsewhere. Returns where
    /// each went and, for each, how many segments of its core it shows and whether it stayed
    /// clear of every ship.
    fn lay(&self, grid: &mut TextGrid, whole: &[bool]) -> (Placed, Vec<(usize, bool)>) {
        let room = Room::of(grid);
        let mut at = vec![None; whole.len()];
        let mut got = vec![(0, false); whole.len()];
        for &i in &self.order {
            let (b, segs) = (&self.boxes[i], &self.labels[i]);
            let core = core(segs);
            let full = if whole[i] { &segs[..] } else { core };
            let name = &core[..core.len().min(1)];
            let clear = (self.boxes, 0, false, false);
            let slid = (self.boxes, (b.x1 - b.x0).max(0) / self.cell.0, false, false);
            // Only a narrow box needs these: every row above or below it can run into a ship,
            // and so can all the room on one side of it.
            let narrow = self.narrow == Some(i);
            let aside = if narrow { slid } else { clear };
            let across = (self.boxes, 0, narrow, false);
            // Before a label covers a ship it tries the other side of its own hull, anywhere
            // along it.
            let flipped = (self.boxes, slid.1, false, true);
            let over = (&[][..], 0, false, false);
            let usual = [
                (full, clear),
                (core, clear),
                (core, aside),
                (core, across),
                (name, clear),
                (core, flipped),
                (name, flipped),
                (core, over),
                (name, over),
            ];
            let urgent = [
                (full, clear),
                (core, clear),
                (core, slid),
                (core, across),
                (core, over),
                (name, clear),
                (name, flipped),
                (name, over),
            ];
            let tries = if urgency(segs) < 2 || self.sailing.get(i) == Some(&true) {
                &urgent[..]
            } else {
                &usual[..]
            };
            let shown = tries.iter().find_map(|&(s, how)| {
                free_spot(grid, b, s, self.cell, how).map(|spot| (spot, s, !how.0.is_empty()))
            });
            let forced = || {
                let len = core.iter().map(|(t, _)| width(t)).sum::<usize>();
                let (col, base) =
                    anchor(b, u16::try_from(len).unwrap_or(u16::MAX), self.cell, room);
                ((col, to_u16(base)), core, false)
            };
            if let Some(((col, row), s, clear)) =
                shown.or_else(|| (self.keep == Some(i)).then(forced))
            {
                grid.put(col, row, s);
                at[i] = Some((col, row));
                got[i] = (s.len().min(core.len()), clear);
            }
        }
        (at, got)
    }
}

/// Writes one label per box and returns where each went, in input order. A label goes beside
/// its hull with an empty cell on each side; when that is taken it tries the rows around,
/// nearest first. A row clear of every ship's box is preferred: a label gives up all but its
/// name before it covers a ship. One whose figure is in the alert or danger tone instead slides
/// along its hull to stay clear, and covers a ship before it gives up what it says. A label with
/// no free row even then is left out (`None`).
///
/// Everything from a label's first `Dim` segment on is an extra: it is shown only while no label
/// shows less of what comes before it, or covers a ship, where it would not with no extras at
/// all, and is left off first when its own label has no room.
///
/// The label of a ship under way (`sailing`) slides and covers as an urgent one does: it passes
/// hulls it cannot keep off, and only for the length of its voyage.
///
/// A box past the last label gets no label, but every label keeps off it as off a ship.
///
/// The `keep` label is placed first and is never left out: with no free row it overwrites the
/// one beside its hull. Then come labels in the alert tone, then in danger (each from the middle
/// of the screen outward), then the others in input order.
pub fn place_labels(
    grid: &mut TextGrid,
    boxes: &[LabelBox],
    labels: &[Vec<Seg>],
    cell: (i32, i32),
    keep: Option<usize>,
) -> Vec<Option<(u16, u16)>> {
    place_labels_marked(
        grid,
        boxes,
        labels,
        cell,
        Marks {
            keep,
            ..Marks::default()
        },
    )
}

/// The labels of a fleet that are placed by more than their own wording.
#[derive(Clone, Copy, Default)]
pub struct Marks<'a> {
    /// The selected label, as `keep` of [`place_labels`].
    pub keep: Option<usize>,
    /// The label of a box much narrower than a hull, as the lighthouse is: it also slides to
    /// either side, as far as the other side of the box, to stay clear of the ships before it
    /// gives up what it says.
    pub narrow: Option<usize>,
    /// Which ships are under way; a ship past the end is not.
    pub sailing: &'a [bool],
}

/// [`place_labels`] for a fleet with the [`Marks`] given.
pub fn place_labels_marked(
    grid: &mut TextGrid,
    boxes: &[LabelBox],
    labels: &[Vec<Seg>],
    cell: (i32, i32),
    marks: Marks,
) -> Vec<Option<(u16, u16)>> {
    let cell = (cell.0.max(1), cell.1.max(1));
    let n = boxes.len().min(labels.len());
    let first = marks.keep.filter(|&k| k < n);
    let mut rest: Vec<usize> = (0..n).filter(|&i| Some(i) != first).collect();
    // Urgent labels slide, so those of one urgency go from the middle of the harbour outward:
    // each outer one then has open sea to slide into. Stable, so the rest keep input order.
    let cols = i32::from(grid.cols());
    let from_middle = |b: &LabelBox| ((b.x0 + b.x1) / cell.0 - cols).abs();
    rest.sort_by_key(|&i| {
        let u = urgency(&labels[i]);
        (u, if u < 2 { from_middle(&boxes[i]) } else { 0 })
    });
    let fleet = Fleet {
        boxes,
        labels,
        cell,
        order: first.into_iter().chain(rest).collect(),
        keep: first,
        sailing: marks.sailing,
        narrow: marks.narrow,
    };
    // Extras are granted one label at a time, each tried on a copy of the grid.
    let mut whole = vec![false; n];
    let bare = fleet.lay(&mut grid.clone(), &whole).1;
    for &i in &fleet.order {
        if core(&labels[i]).len() < labels[i].len() {
            whole[i] = true;
            let tried = fleet.lay(&mut grid.clone(), &whole).1;
            whole[i] = tried
                .iter()
                .zip(&bare)
                .all(|(now, then)| now.0 >= then.0 && now.1 >= then.1);
        }
    }
    fleet.lay(grid, &whole).0
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod extreme_tests;

#[cfg(test)]
mod avoid_tests;

#[cfg(test)]
mod crowd_tests;

#[cfg(test)]
mod size_tests;
