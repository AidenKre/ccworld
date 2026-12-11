//! Where one label fits: the cells beside a hull, and the search for a free row near them.
//!
//! Must not know: the order labels are placed in, or what they say beyond their length.

use super::{BOTTOM_ROWS, FIRST_ROW, LabelBox, TextGrid};
use crate::text::width;
use crate::ui::text::Seg;

/// How far a label may go in a grid: its columns and the last row a label may use.
#[derive(Clone, Copy)]
pub(super) struct Room {
    /// Columns of the grid.
    cols: i32,
    /// The last row a ship label may use.
    last_row: i32,
}

impl Room {
    /// The room `grid` gives. A grid too short for any label gives the first row only.
    pub(super) fn of(grid: &TextGrid) -> Room {
        Room {
            cols: i32::from(grid.cols()),
            last_row: (i32::from(grid.rows()) - BOTTOM_ROWS).max(FIRST_ROW),
        }
    }
}

/// A cell index from a pixel-derived number: at least 0, at most `u16::MAX`.
pub(super) fn to_u16(v: i32) -> u16 {
    u16::try_from(v.max(0)).unwrap_or(u16::MAX)
}

/// The column a label of `len` cells starts at beside its hull, and the row it would like.
pub(super) fn anchor(b: &LabelBox, len: u16, cell: (i32, i32), room: Room) -> (u16, i32) {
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

/// Whether a box in `boxes` is a tower to the label of `len` cells beside the hull `b`: less than
/// half as wide as that hull, and within the pixels the label can reach by sliding along the
/// hull, in the rows it tries.
pub(super) fn tower_beside(
    boxes: &[LabelBox],
    b: &LabelBox,
    len: u16,
    cell: (i32, i32),
    room: Room,
) -> bool {
    let hull = b.x1.saturating_sub(b.x0);
    let (_, base) = anchor(b, len, cell, room);
    let top = base.saturating_sub(3).saturating_mul(cell.1);
    let bottom = base
        .saturating_add(4)
        .saturating_mul(cell.1)
        .saturating_sub(1);
    let left = b.x0.saturating_sub(hull);
    let right =
        b.x1.saturating_add(hull)
            .saturating_add(i32::from(len).saturating_mul(cell.0));
    boxes.iter().any(|t| {
        t.x1.saturating_sub(t.x0).saturating_mul(2) < hull
            && t.x0 <= right
            && left <= t.x1
            && t.top <= bottom
            && top <= t.waterline
    })
}

/// Whether `len` cells from (`col`, `row`) cover no pixel of any box in `ships`.
pub(super) fn clear_of(
    ships: &[LabelBox],
    (col, row): (u16, u16),
    len: u16,
    cell: (i32, i32),
) -> bool {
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
pub(super) fn free_spot(
    grid: &TextGrid,
    b: &LabelBox,
    segs: &[Seg],
    cell: (i32, i32),
    (avoid, slide, west, flip): How<'_>,
) -> Option<(u16, u16)> {
    let len = u16::try_from(segs.iter().map(|(t, _)| width(t)).sum::<usize>()).unwrap_or(u16::MAX);
    let room = Room::of(grid);
    let (col, base) = anchor(b, len, cell, room);
    let rows = if flip {
        [flip_row(b, cell, room), None, None, None, None, None, None]
    } else {
        [0, 1, -1, 2, -2, 3, -3].map(|d| Some(base + d))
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
        .flatten()
        .filter(|r| (FIRST_ROW..=room.last_row).contains(r))
        .map(to_u16)
        .flat_map(|r| cols().map(move |c| (c, r)))
        .find(|&(c, r)| {
            grid.is_free(c.saturating_sub(1), r, len.saturating_add(2))
                && clear_of(avoid, (c, r), len, cell)
        })
}
