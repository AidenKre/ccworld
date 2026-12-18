//! Writing again only the ship labels of a text plan that changed, for a plan that differs from
//! the last one in nothing else.
//!
//! Must not know: what a label says, how the plan is made.

use super::{TextPlan, island};
use crate::ui::hud::put_bar;
use crate::ui::labels::{TextGrid, place_spots};
use crate::ui::text::cells;
use std::ops::Range;

/// The columns and rows of a rectangle of cells.
type Rect = (Range<u16>, Range<u16>);

/// Whether two rectangles share a cell.
fn meet(a: &Rect, b: &Rect) -> bool {
    a.0.start < b.0.end && b.0.start < a.0.end && a.1.start < b.1.end && b.1.start < a.1.end
}

/// Whether one of `listed`, which are (column, row), lies in `rect`.
fn holds(rect: &Rect, listed: &[(u16, u16)]) -> bool {
    listed
        .iter()
        .any(|&(col, row)| rect.0.contains(&col) && rect.1.contains(&row))
}

/// Whether `old` and `new` are the same in all but the top bar and the words of their ship labels. Every field is
/// named, so a field added to the plan is not left out of the comparison.
fn alike_but_labels(old: &TextPlan, new: &TextPlan) -> bool {
    let TextPlan {
        size,
        hud,
        labels,
        spots,
        chosen,
        keeper,
        lit,
        panel,
        reserved,
        said,
    } = old;
    *size == new.size
        && labels.len() == new.labels.len()
        && spots.len() == labels.len()
        && *spots == new.spots
        && hud.same_below_bar(&new.hud)
        && *chosen == new.chosen
        && *keeper == new.keeper
        && *lit == new.lit
        && *panel == new.panel
        && *reserved == new.reserved
        && *said == new.said
}

/// The rectangles of the layer that no ship label may lie over: the rows of the keeper's answer
/// and of the panel, and the rows of the keeper's label.
fn others(plan: &TextPlan) -> Vec<Rect> {
    let (cols, rows) = plan.size;
    let said = u16::try_from(plan.said.len()).unwrap_or(u16::MAX);
    let mut out = vec![
        (0..cols, 1..said.saturating_add(1)),
        (0..cols, rows.saturating_sub(3)..rows),
    ];
    if let Some((words, (col, row), room)) = &plan.keeper {
        let room_cells = u16::try_from(*room).unwrap_or(u16::MAX);
        let row = island::below(&plan.lit, *col, room_cells, *row);
        let len = u16::try_from(cells(words)).unwrap_or(u16::MAX);
        let end = col.saturating_add(len.max(room_cells)).saturating_add(2);
        out.push((col.saturating_sub(1)..end, row..row.saturating_add(1)));
    }
    out
}

/// Brings `grid`, which holds the cells of `old`, to `new` by writing again only the top bar and
/// the labels whose words differ, and returns whether it did. It does so only when `new` differs
/// from `old` in those alone, and the cells each of them can touch meet no other label, no other
/// part of the layer and no cell of the markers: then each is written to the same cells whether
/// the rest is written with it or not. Otherwise `grid` is left as it was.
pub(super) fn patch(grid: &mut TextGrid, old: &TextPlan, new: &TextPlan) -> bool {
    if !alike_but_labels(old, new) {
        return false;
    }
    // A changed label may leave cells that its old words wrote, so it is judged by both.
    let touched: Vec<(Rect, bool)> = (0..new.labels.len())
        .map(|i| {
            let now = new.spots[i].touched(&new.labels[i]);
            if old.labels[i] == new.labels[i] {
                return (now, false);
            }
            let was = new.spots[i].touched(&old.labels[i]);
            let both = (
                now.0.start.min(was.0.start)..now.0.end.max(was.0.end),
                now.1.start.min(was.1.start)..now.1.end.max(was.1.end),
            );
            (both, true)
        })
        .collect();
    let rest = others(new);
    // Nothing but the bar is written on the top row: the labels start under it and the answer
    // under them.
    let bar = (0..new.size.0, 0..1);
    let free = |rect: &Rect, own: Option<usize>| {
        touched
            .iter()
            .enumerate()
            .all(|(j, (t, _))| Some(j) == own || !meet(rect, t))
            && !rest.iter().any(|r| meet(rect, r))
            && !holds(rect, &new.lit)
            && !holds(rect, &new.reserved)
    };
    let bar_moved = old.hud != new.hud;
    let changed = || touched.iter().enumerate().filter(|(_, (_, moved))| *moved);
    if (bar_moved && !free(&bar, None))
        || !changed().all(|(i, (rect, _))| free(rect, Some(i)) && !meet(rect, &bar))
    {
        return false;
    }
    if bar_moved {
        grid.blank(&bar.0, &bar.1);
        put_bar(grid, &new.hud);
    }
    for (i, ((cols, rows), _)) in changed() {
        grid.blank(cols, rows);
        place_spots(grid, &new.spots[i..=i], &new.labels[i..=i], None);
    }
    true
}
