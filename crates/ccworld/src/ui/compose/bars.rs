//! Places the top bar and panel shades and keeps the affected rows current for their reader.
//!
//! Must not know what the bars say or how a frame is presented.

use std::num::NonZeroU16;

use super::frames::{CELL_H, Trace};
use super::parts::Named;
use super::{BAR_ALPHA, PANEL_ALPHA, SHADE};
use crate::render::octant::RowShades;
use crate::ui::labels::PANEL_ROWS;
use crate::ui::marker::Marker;
use crate::world::canvas::{BLOCK_CELLS, Canvas};

#[cfg(test)]
mod tests;

/// The whole rows shaded by the two bars of a composed window.
#[derive(Clone, Copy)]
pub(super) struct Bars {
    /// Number of rows at the top, including the keeper's answer.
    pub(super) top: NonZeroU16,
    /// First row of the bottom panel.
    panel: u16,
}

impl Bars {
    /// Places the bars in a window of `rows` cells, with `answer` rows under the top bar.
    pub(super) fn for_answer(answer: usize, rows: u16) -> Self {
        let count = u16::try_from(answer).unwrap_or(0).saturating_add(1);
        Self::from_top(NonZeroU16::new(count).unwrap_or(NonZeroU16::MIN), rows)
    }

    /// Recovers the bars of the last compose from its top band's height and window height.
    pub(super) fn from_top(top: NonZeroU16, rows: u16) -> Self {
        let panel = rows.saturating_sub(u16::try_from(PANEL_ROWS).unwrap_or(0));
        Self { top, panel }
    }

    /// The first and last pixel rows between the bars, where selection brackets may lie.
    pub(super) fn interior(self) -> (i32, i32) {
        (
            i32::from(self.top.get()) * CELL_H,
            i32::from(self.panel) * CELL_H - 1,
        )
    }

    /// Whether later drawing can be done before applying the bars at sample time.
    pub(super) fn can_defer(self, (named, iced): Named, marker: Option<Marker>) -> bool {
        !iced
            && named.is_none_or(|(_, row, _)| (self.top.get()..self.panel).contains(&row))
            // A marker clipped past itself can still paint an arm at either edge.
            && marker.is_none_or(|m| m.outer.y0 <= m.outer.y1)
    }

    /// Darkens both bars on the canvas, before any later drawing that may overlap them.
    pub(super) fn paint(self, canvas: &mut Canvas, trace: &mut Trace) {
        let (first, last) = self.interior();
        let (right, bottom) = (canvas.width() - 1, canvas.height() - 1);
        trace.rect(canvas, ((0, 0), (right, first - 1)), SHADE, BAR_ALPHA);
        trace.rect(canvas, ((0, last + 1), (right, bottom)), SHADE, PANEL_ALPHA);
    }

    /// Samples to darken at encoding time, using the same blend as painting the bars.
    pub(super) fn shades(self) -> RowShades {
        RowShades::new(
            (self.top.get(), self.panel),
            SHADE,
            (BAR_ALPHA, PANEL_ALPHA),
        )
    }

    /// Reports rows whose deferred shade changed, without asking the base to restore them.
    pub(super) fn mark_changes(
        self,
        canvas: &mut Canvas,
        (cols, rows): (u16, u16),
        previous: Option<NonZeroU16>,
        next: Option<NonZeroU16>,
    ) {
        let before = previous.map_or(0, NonZeroU16::get);
        let after = next.map_or(0, NonZeroU16::get);
        let top = before.min(after)..before.max(after);
        let panel = (self.panel..rows).filter(|_| previous.is_some() != next.is_some());
        for row in top.chain(panel) {
            for col in (0..cols).step_by(BLOCK_CELLS) {
                canvas.mark_changed(2 * i32::from(col), CELL_H * i32::from(row));
            }
        }
    }
}
