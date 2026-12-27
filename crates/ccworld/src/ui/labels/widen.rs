//! How far right of its slot a name may run: into the cells no other label and no kept-free cell
//! needs on its row.
//!
//! Must not know: which ship a label is for, how the grid is written.

use super::{FREE_CELLS, LabelSpot};
use crate::text::width;
use crate::ui::text::{Seg, cells};

/// The cells the first line of the label `words` takes in the slot of `spot`, and those of its
/// second line when it has one, before the name runs past the slot.
pub(super) fn line_widths(spot: &LabelSpot, words: &[Seg]) -> (usize, Option<usize>) {
    let total = cells(words);
    if total <= spot.room {
        return (total, None);
    }
    let name = words.first().map_or(0, |(text, _)| width(text));
    // The second line starts at the figure's first word, with no spaces before it.
    let spaces = words.get(1).map_or(0, |(text, _)| {
        width(text).saturating_sub(width(text.trim_start()))
    });
    let reach = spot.room.max(usize::from(FREE_CELLS));
    let figure = total.saturating_sub(name).saturating_sub(spaces).min(reach);
    (name.min(spot.room), (figure > 0).then_some(figure))
}

/// Gives each spot the cells its name may run to, in a grid `cols` wide: its slot's, and past
/// them the free cells up to one empty cell before the next label's first cell on the row, the
/// grid's edge or one of the `reserved` cells, which are (column, row). `other` is a line of
/// text that is none of the labels', as (column, row, cells). A name never runs on over the
/// words of a line that starts left of it and passes its slot.
///
/// A sailing ship's label is drawn beneath the others, so it limits no other name, and its own
/// name may run to its full length.
///
/// The other labels count by the width their own slots give them, so no spot depends on how far
/// another name runs, and a label's own words change nothing but whether its name needs the
/// cells at all.
pub fn widen(
    spots: &mut [LabelSpot],
    labels: &[Vec<Seg>],
    cols: u16,
    reserved: &[(u16, u16)],
    other: Option<(u16, u16, u16)>,
) {
    let n = spots.len().min(labels.len());
    for i in 0..n {
        let spot = spots[i];
        let name = labels[i].first().map_or(0, |(text, _)| width(text));
        if name <= spot.room {
            continue;
        }
        if spot.moving {
            spots[i].free = name;
            continue;
        }
        let col = usize::from(spot.col);
        let end = col + spot.room;
        let mut free = usize::from(cols).saturating_sub(col);
        let mut meet = |from: u16, wide: usize| {
            let from = usize::from(from);
            if from > col {
                free = free.min(from - col - 1);
            } else if from + wide > end {
                free = spot.room;
            }
        };
        // The label itself starts at `col` and ends inside its slot, so it limits nothing.
        for (s, words) in spots.iter().zip(labels) {
            // The second line is on the row under the first.
            let depth = spot.row.checked_sub(s.row);
            if s.moving || !matches!(depth, Some(0 | 1)) {
                continue;
            }
            let (one, two) = line_widths(s, words);
            if let Some(wide) = if depth == Some(0) { Some(one) } else { two } {
                meet(s.col, wide);
            }
        }
        if let Some((from, row, wide)) = other
            && row == spot.row
        {
            meet(from, usize::from(wide));
        }
        for &(c, row) in reserved {
            let c = usize::from(c);
            if row == spot.row && c >= end {
                free = free.min(c - col);
            }
        }
        spots[i].free = free.max(spot.room);
    }
}
