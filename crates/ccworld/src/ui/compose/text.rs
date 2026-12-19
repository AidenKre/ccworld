//! The text layer of a frame: the top bar and panel, the label of each ship and of the keeper,
//! and the cells the selection marker keeps free of text.
//!
//! Must not know: pixels beyond where the island's middle falls, how the text is drawn over it.

use super::{ComposeInput, island};
use crate::ui::hud::{Hud, draw_hud, draw_lighthouse_panel};
use crate::ui::labels::{LabelAnchor, TextGrid, place_labels};
use crate::ui::marker::Marker;
use crate::ui::ships::Placed;
use crate::ui::text::{Seg, detail_lines, keeper_label, keeper_room, ship_label};
use crate::world::fixed::fx;
use crate::world::fleet_draw::DrawnShip;
use crate::world::geo::View;

/// Where the label of the ship `p`, drawn as `d` in picture `pic` with cells of `cell` pixels,
/// hangs: from the cell row after the one the marker round its hull's foot could lie in, so the
/// label stays put whether or not the ship is selected or has ice, and, while the ship sails,
/// at the berth it sails to; from the left edge of its berth's slot for
/// a ship at the gray dock (so the labels of a row of ships never cross), else from one cell
/// in from the left edge its sprite has facing right, which a turn does not move. `rows` are
/// the pixel rows the marker is kept between.
pub(super) fn anchor(
    p: &Placed,
    d: &DrawnShip,
    pic: &View,
    cell: (i32, i32),
    rows: (i32, i32),
) -> LabelAnchor {
    // A sailing ship's label waits at the berth it sails to, so a label never rides over
    // another ship's while the two cross.
    let (dx, dy) = if p.draw.fx.underway {
        let (bx, by) = pic.to_screen(p.berth.0, p.berth.1);
        let (sx, sy) = pic.to_screen(p.draw.x, p.draw.y);
        (bx - sx, by - sy)
    } else {
        (0, 0)
    };
    let below = Marker::round(d.bare, pic.k, rows).outer.y1 + dy;
    // The slot's middle, which a ship at rest has its hull's middle at, and not the middle of
    // a hull that turns on its way in: the label would otherwise jump on arrival.
    let mid = if p.draw.fx.underway {
        pic.to_screen(p.berth.0, p.berth.1).0
    } else {
        d.spot.0
    };
    match p.pitch.map(|units| pic.len(fx(units), 1)) {
        Some(room) => LabelAnchor {
            left: mid - room / 2,
            below,
            room: Some(room),
        },
        None => LabelAnchor {
            left: facing_right_edge(p, d, pic) + dx + cell.0,
            below,
            room: None,
        },
    }
}

/// The left edge of the sprite `d` of the ship `p`, if it faced right. A ship facing left is
/// that sprite mirrored about the pixel its hull's middle is at, so its right edge reflects to
/// the left one, and a ship that turns round keeps its edge.
fn facing_right_edge(p: &Placed, d: &DrawnShip, pic: &View) -> i32 {
    if p.draw.mirror {
        2 * pic.to_screen(p.draw.x, p.draw.y).0 - d.x1
    } else {
        d.x0
    }
}

/// Writes the text layer into `grid`, which it empties and sizes to `cols` x `rows` first: top
/// bar and panel, the keeper's label across the island of picture `pic` while it runs, one
/// label per ship of `placed`, and the cells of `marker`, the brackets round the selection,
/// kept free of text. While `light.0` says the lighthouse is selected it has its panel;
/// `light.1` is the lighthouse's own marker, whose cells the keeper's label keeps off whether
/// or not it is selected. Returns the keeper label's first cell and width, for the shade under
/// it. The composer hands in the one grid it keeps between frames, so a frame blanks only the
/// cells the last one wrote.
pub(super) fn label_grid(
    grid: &mut TextGrid,
    input: &ComposeInput,
    selected: Option<&str>,
    (placed, anchors): (&[&Placed], &[LabelAnchor]),
    light: (bool, &Marker),
    marker: Option<Marker>,
    (pic, cell, (cols, rows)): (&View, (i32, i32), (u16, u16)),
) -> Option<(u16, u16, u16)> {
    let view = input.view;
    grid.reset(cols, rows);
    draw_hud(
        grid,
        &Hud {
            view,
            selected: selected.and_then(|id| view.ships.iter().find(|s| s.id == id)),
            rename: input.rename,
            notices: input.notices,
            now_ms: input.now_ms,
            local: input.local,
        },
    );
    let (now_ms, local) = (input.now_ms, input.local);
    let labels: Vec<Vec<Seg>> = placed
        .iter()
        .map(|p| ship_label(&view.ships[p.ship_idx], input.now_ms))
        .collect();
    let chosen = placed
        .iter()
        .position(|p| Some(view.ships[p.ship_idx].id.as_str()) == selected);
    place_labels(grid, anchors, &labels, cell, chosen);
    // After the ship labels, which may lie over the island, so its name is never cut; below the
    // lighthouse's own brackets, which would otherwise be lost under it.
    let lit = light.1.cells(cell, (cols, rows));
    let named = view.keeper.as_ref().map(|k| {
        let words = keeper_label(k, now_ms);
        let room = keeper_room(&words);
        island::put(grid, pic, &words, room, cell, &lit)
    });
    if light.0 {
        let doing = view
            .keeper
            .as_ref()
            .map(|k| (k.name.as_str(), detail_lines(k, view, now_ms, local)));
        let panel = doing
            .as_ref()
            .map(|(name, (one, two))| (*name, one.as_slice(), two.as_slice()));
        draw_lighthouse_panel(grid, panel);
    }
    // Last, so that it takes only the cells no text holds: a label is never cut by it.
    if let Some(marker) = marker {
        marker.reserve(grid, cell);
    }
    named
}
