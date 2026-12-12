//! The helpers of one composed frame: the ships' crews, the text cells, the shades that darken
//! the picture under bars and text, and the boxes the labels keep off.
//!
//! Must not know: terminal bytes, how the picture itself is painted.

use super::frames::Trace;
use super::{BAR_ALPHA, ICE_TEXT_ALPHA, ISLAND_TEXT_ALPHA, PANEL_ALPHA, SHADE, tone_rgb};
use crate::model::types::FleetView;
use crate::render::octant::TextCell;
use crate::ui::hud::answer_lines;
use crate::ui::labels::{LabelBox, PANEL_ROWS, RESERVED, TextGrid};
use crate::ui::ships::Placed;
use crate::world::canvas::Canvas;
use crate::world::dory::Crews;
use crate::world::extent::Rect;
use crate::world::fleet_draw::{DrawnShip, ShipDraw};
use crate::world::geo::View;
use crate::world::pulse::lighthouse_box;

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

/// The ships in view with the boxes their labels keep off, as (ship, box) in order: `shown`
/// pairs each placed ship with the box the scene drew it in.
pub(super) fn label_boxes<'a>(
    shown: impl Iterator<Item = ((&'a Placed, &'a DrawnShip), &'a bool)>,
) -> (Vec<&'a Placed>, Vec<LabelBox>) {
    shown
        .map(|((p, d), _)| {
            let b = LabelBox {
                x0: d.x0,
                top: d.top,
                x1: d.x1,
                waterline: d.waterline,
                above: p.label_above,
            };
            (p, b)
        })
        .unzip()
}

/// The glyphs of `grid` in the colours of their tones.
pub(super) fn text_cells(grid: &TextGrid) -> Vec<TextCell> {
    grid.cells()
        .into_iter()
        .map(|(col, row, ch, tone)| TextCell {
            col,
            row,
            ch,
            fg: tone_rgb(tone),
            bold: tone.is_bold(),
        })
        .collect()
}

/// Darkens the top `bar_rows` rows of text cells of `cell` pixels (the top bar and the keeper's
/// answer) and the panel's rows at the bottom of `canvas`. Returns the pixel rows between the
/// two, which the selection marker keeps to.
pub(super) fn shade_bars(
    canvas: &mut Canvas,
    cell: (i32, i32),
    bar_rows: i32,
    trace: &mut Trace,
) -> (i32, i32) {
    let (w, h) = (canvas.width(), canvas.height());
    trace.rect(
        canvas,
        ((0, 0), (w - 1, bar_rows * cell.1 - 1)),
        SHADE,
        BAR_ALPHA,
    );
    let panel = h - PANEL_ROWS * cell.1;
    trace.rect(canvas, ((0, panel), (w - 1, h - 1)), SHADE, PANEL_ALPHA);
    (bar_rows * cell.1, panel - 1)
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
pub(super) fn shade_text(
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

/// The keeper label's first cell and width while it runs, and whether there is sea ice.
pub(super) type Named = (Option<(u16, u16, u16)>, bool);

/// The box of the lighthouse whose lamp is at `lamp`, for the ship labels to keep off.
pub(super) fn light_box(pic: &View, lamp: (i32, i32)) -> LabelBox {
    let (x0, top, x1, waterline) = lighthouse_box(pic, lamp);
    LabelBox {
        x0,
        top,
        x1,
        waterline,
        above: true,
    }
}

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
