//! The frame an image of the other window is shown as: thin edges on its outermost cells,
//! blank inside, and a label where there is room for one. One row high it is a bar, and one
//! or two columns wide a bar down its left side. An edge is left open where the image goes on
//! past what is shown.
//!
//! Must not know: what the keys do, how the screen is read.

use std::ops::Range;

use ccworld_term::{Cell, Frame, PaneImage, Style};

use crate::text::width;
use crate::ui::compose::tone_rgb;
use crate::ui::settings::BG;
use crate::ui::text::Tone;

/// The label where Enter leaves the box for the session's tab.
pub(super) const ENTER_LABEL: &str = "image · Enter goes to its tab";
/// The label where it does not.
pub(super) const TAB_LABEL: &str = "image · see it in its tab";
/// The label where neither fits.
const SHORT_LABEL: &str = "image";

/// How the cells of an image are drawn; `cursor` swaps the colours.
pub(super) fn style(cursor: bool) -> Style {
    let (mut fg, mut bg) = (tone_rgb(Tone::Quiet), BG);
    if cursor {
        std::mem::swap(&mut fg, &mut bg);
    }
    Style {
        fg,
        bg,
        bold: false,
    }
}

/// Draws over the cells of `image` that the box shows: the first `cols` columns of the
/// screen's rows `shown`, the first of which is at `origin`. The cells are already blank and
/// in [`style`].
pub(super) fn draw(
    frame: &mut Frame,
    origin: (u16, u16),
    (cols, shown): (usize, Range<usize>),
    image: &PaneImage,
    label: &str,
) {
    let (left, right) = (image.col, (image.col + image.cols).min(cols));
    let top = image.row.max(shown.start);
    let bottom = (image.row + image.rows).min(shown.end);
    if left >= right || top >= bottom {
        return;
    }
    // Which sides of what is in view are sides of the image.
    let above = !image.cut_top && top == image.row;
    let below = bottom == image.row + image.rows;
    let before = !image.cut_left;
    let after = right == image.col + image.cols;
    let mut put = |col: usize, row: usize, ch: char| {
        let at = (
            u16::try_from(col)
                .ok()
                .and_then(|col| origin.0.checked_add(col)),
            u16::try_from(row - shown.start)
                .ok()
                .and_then(|row| origin.1.checked_add(row)),
        );
        if let (Some(col), Some(row)) = at
            && let Some(Cell::Glyph { style, .. }) = frame.get(col, row)
        {
            frame.set(col, row, Cell::Glyph { ch, style });
        }
    };
    let (flat, narrow) = (image.rows == 1, image.cols <= 2);
    for row in top..bottom {
        for col in left..right {
            let on_top = above && row == top;
            let on_bottom = below && row + 1 == bottom;
            let on_left = before && col == left;
            let on_right = after && col + 1 == right;
            let ch = match (on_top, on_bottom, on_left, on_right) {
                _ if narrow && flat => '─',
                _ if narrow && col == left => '│',
                _ if narrow => continue,
                _ if flat => '─',
                (true, _, true, _) => '┌',
                (true, _, _, true) => '┐',
                (_, true, true, _) => '└',
                (_, true, _, true) => '┘',
                (true, ..) | (_, true, ..) => '─',
                (_, _, true, _) | (_, _, _, true) => '│',
                _ => continue,
            };
            put(col, row, ch);
        }
    }
    if narrow {
        return;
    }
    // Between the edges; an image with no row between them has the label set into one.
    let from = left + usize::from(before);
    let room = (right - usize::from(after)).saturating_sub(from);
    let inside = top + usize::from(above && !flat)..bottom - usize::from(below && !flat);
    let row = if inside.is_empty() {
        top
    } else {
        inside.start + (inside.len() - 1) / 2
    };
    let fitting = [label, SHORT_LABEL]
        .into_iter()
        .find(|text| width(text) + 2 <= room);
    if let Some(text) = fitting {
        let start = from + (room - width(text) - 2) / 2;
        let padded = [" ", text, " "].concat();
        for (col, ch) in (start..).zip(padded.chars()) {
            put(col, row, ch);
        }
    }
}
