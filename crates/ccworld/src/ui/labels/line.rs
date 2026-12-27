//! One line of one label written over the lines already there: how it keeps itself apart from
//! the names it would run into.
//!
//! Must not know: which ship a label is for, the order the labels are written in.

use super::{Hung, Seg, TextGrid, Tone, fit};

/// Whether a label says more than a name and a figure of how busy its ship is: its state, in a
/// tone that asks for a person or reports an end.
fn urgent(label: &[Seg]) -> bool {
    label
        .iter()
        .skip(1)
        .any(|(_, tone)| matches!(tone, Tone::Alert | Tone::Danger | Tone::Good))
}

/// Whether a label says its ship waits for the person's answer.
pub(super) fn blocked(label: &[Seg]) -> bool {
    label.iter().skip(1).any(|(_, tone)| *tone == Tone::Alert)
}

/// Whether a label gives its ship's state in words, whichever tone: the [`urgent`] ones and the
/// quiet `limit`. Its name is not covered by a figure.
pub(super) fn stated(label: &[Seg]) -> bool {
    urgent(label) || label.iter().skip(1).any(|(_, tone)| *tone == Tone::Quiet)
}

/// `line`, which starts at (`col`, `row`), cut with `…` before the first of the `names` spans
/// it would reach, and empty when it starts inside one.
fn clip(line: &[Seg], col: u16, row: u16, names: &[(u16, u16, u16)]) -> Vec<Seg> {
    let room = names
        .iter()
        .filter(|&&(r, _, to)| r == row && to > col)
        .map(|&(_, from, _)| usize::from(from.saturating_sub(col)))
        .min();
    room.map_or_else(|| line.to_vec(), |cells| fit(line, cells))
}

/// Writes line `depth` of the label `words`, hung as `h`, if it has one. `written` holds the
/// row, first column and end of every line written before it, `names` those of the first
/// lines that state something.
pub(super) fn draw_line(
    grid: &mut TextGrid,
    (h, words): (&Hung, &[Seg]),
    depth: usize,
    written: &mut Vec<(u16, u16, u16)>,
    names: &mut Vec<(u16, u16, u16)>,
) {
    let Some(line) = h.lines.get(depth) else {
        return;
    };
    let row = h.row.saturating_add(u16::try_from(depth).unwrap_or(0));
    let loud = stated(words);
    let line = if depth > 0 && !loud {
        clip(line, h.col, row, names)
    } else {
        line.clone()
    };
    // A label that tells of a waiting ship keeps its name a word of its own against the label
    // it lies over, and not against the scene's text.
    let after = |&(r, from, to): &(u16, u16, u16)| r == row && from < h.col && h.col <= to;
    if urgent(words) && written.iter().any(after) {
        grid.clear_before(h.col, row);
    }
    // A state starting one empty cell after another label's name reads as that name's own
    // state, so the name is cut short to leave a wider gap.
    let abuts = |&(r, from, to): &(u16, u16, u16)| r == row && from < h.col && h.col == to + 1;
    if depth > 0 && loud && written.iter().any(abuts) {
        grid.cut_before_gap(h.col, row);
    }
    let end = grid.put(h.col, row, &line);
    written.push((row, h.col, end));
    if depth == 0 && loud {
        names.push((row, h.col, end));
    }
}
