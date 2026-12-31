//! The helpers of one composed frame: the ships' crews, the text cells, the shade under text,
//! and the rows of the keeper's answer.
//!
//! Must not know: terminal bytes, how the picture itself is painted.

use super::frames::{CELL_H, CELL_W, Trace};
use super::{ICE_TEXT_ALPHA, ISLAND_TEXT_ALPHA, SHADE, tone_rgb};
use crate::model::types::FleetView;
use crate::render::octant::TextCell;
use crate::ui::cold::chill;
use crate::ui::hud::answer_lines;
use crate::ui::labels::{RESERVED, TextGrid};
use crate::ui::marker::{Marker, Phase};
use crate::ui::ships::{Placed, slacken};
use crate::world::canvas::Canvas;
use crate::world::dory::Crews;
use crate::world::extent::Rect;
use crate::world::fleet_draw::{DrawnShip, ShipDraw};
use crate::world::geo::View;

/// Gives the ships of `placed` the looks that come with time alone, as of `now_ms` on the wall
/// clock: the ice of a cache going cold and the slack sails of a quiet session.
pub(super) fn by_the_clock(placed: &mut [Placed], view: &FleetView, now_ms: u64) {
    chill(placed, view, now_ms);
    slacken(placed, view, now_ms);
}

/// The ships the scene draws, `placed` then `ghosts`, with their dories at `t_ms`. Ghosts go
/// last, so the boxes the scene returns start with `placed`'s, in order. A ghost is marked
/// underway first, as it is sailing: that stows its dories instead of letting it keep a crew.
pub(super) fn with_crews(
    crews: &mut Crews,
    placed: &[Placed],
    ghosts: Vec<ShipDraw>,
    t_ms: u64,
) -> Vec<ShipDraw> {
    let mut sprites: Vec<_> = placed
        .iter()
        .map(|p| p.draw.clone())
        .chain(ghosts.into_iter().map(|mut g| {
            g.fx.underway = true;
            g
        }))
        .collect();
    crews.advance(&mut sprites, t_ms);
    sprites
}

/// Replaces the contents of `out` with the glyphs of `grid` in the colours of their tones, in
/// row-major order. `out` keeps its memory, so a frame allocates nothing for them.
pub(super) fn text_cells(grid: &TextGrid, out: &mut Vec<TextCell>) {
    out.clear();
    out.extend(grid.iter().map(|(col, row, ch, tone)| TextCell {
        col,
        row,
        ch,
        fg: tone_rgb(tone),
        bold: tone.is_bold(),
    }));
}

/// The box of what is drawn of the selected ship, `None` when it is not in the picture. `drawn`
/// holds the boxes the scene gave the ships of `placed`, in order (ghosts follow).
pub(super) fn selected_body(
    placed: &[Placed],
    seen: &[bool],
    drawn: &[DrawnShip],
    view: &FleetView,
    selected: Option<&str>,
) -> Option<Rect> {
    let at = (0..placed.len())
        .find(|&i| seen[i] && Some(view.ships[placed[i].ship_idx].id.as_str()) == selected)?;
    Some(drawn[at].body)
}

/// Darkens the picture under the text `cells` of `cell` pixels: a band under the keeper's label
/// where `named.0` puts it, and while `named.1` says there is sea ice, each other glyph's cell.
/// The marker's reserved cells draw nothing and are left alone.
fn shade_text(
    canvas: &mut Canvas,
    cells: &[TextCell],
    cell: (i32, i32),
    named: Named,
    trace: &mut Trace,
) {
    let (named, iced) = named;
    let on_name = |t: &TextCell| {
        named.is_some_and(|(col, row, len)| t.row == row && (col..col + len).contains(&t.col))
    };
    if let Some((col, row, len)) = named {
        let (left, top) = (i32::from(col) * cell.0, i32::from(row) * cell.1);
        let corner = (left + i32::from(len) * cell.0 - 1, top + cell.1 - 1);
        trace.rect(canvas, ((left, top), corner), SHADE, ISLAND_TEXT_ALPHA);
    }
    if iced {
        for glyph in cells
            .iter()
            .filter(|t| t.ch != ' ' && t.ch != RESERVED && !on_name(t))
        {
            let left = i32::from(glyph.col) * cell.0;
            let top = i32::from(glyph.row) * cell.1;
            let corner = (left + cell.0 - 1, top + cell.1 - 1);
            trace.rect(canvas, ((left, top), corner), SHADE, ICE_TEXT_ALPHA);
        }
    }
}

/// Paints the brackets of `marker` in its phase, shades what is under the text of `cells`, and
/// leaves the cells the brackets touch their own colour: the last that is drawn on the picture.
pub(super) fn finish_picture(
    canvas: &mut Canvas,
    cells: &[TextCell],
    (cell, named): ((i32, i32), Named),
    marker: Option<(Marker, Phase)>,
    trace: &mut Trace,
) {
    if let Some((m, phase)) = marker {
        m.paint_with(phase, |from, to, colour| {
            trace.rect(canvas, (from, to), colour, 256);
        });
    }
    shade_text(canvas, cells, cell, named, trace);
    if let Some((m, phase)) = marker {
        m.settle(canvas, phase, (CELL_W, CELL_H));
    }
    trace.marked(marker);
}

/// The keeper label's first cell and width while it runs, and whether there is sea ice.
pub(super) type Named = (Option<(u16, u16, u16)>, bool);

/// The rows the keeper's answer takes under the top bar; none while there is no answer.
pub(super) fn answer_rows(answer: Option<&str>, cols: u16) -> Vec<String> {
    answer.map_or_else(Vec::new, |answer| answer_lines(answer, cols))
}

/// Whether the middle of the hull of `d` is in picture `pic`. A ship less than half in, sailing
/// in or off, gets no label, marker, arrow-key stop or spotlight: a label would sit pinned to
/// the picture's edge beside a sliver of hull.
pub(super) fn in_picture(pic: &View, d: &ShipDraw) -> bool {
    (0..pic.w).contains(&pic.to_screen(d.x, d.y).0)
}
