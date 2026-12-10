//! The text layer of a frame: the top bar and panel, the label of each ship and of the keeper,
//! and the cells the selection marker keeps free of text.
//!
//! Must not know: pixels beyond where the island's middle falls, how the text is drawn over it.

use super::{ComposeInput, island};
use crate::ui::hud::{Hud, draw_hud, draw_lighthouse_panel};
use crate::ui::labels::{LabelBox, Marks, TextGrid, place_labels_marked};
use crate::ui::marker::Marker;
use crate::ui::ships::Placed;
use crate::ui::text::{Seg, detail_lines, keeper_label, keeper_room, ship_label};
use crate::world::geo::View;

/// The text layer: top bar and panel, the keeper's label across the island of picture `pic`
/// while it runs, one label per ship of `placed`, and the cells of `marker`, the brackets round
/// the selection, kept free of text. While `light.1` says the lighthouse at `light.0` is selected
/// it has its panel; `light.2` is the lighthouse's own marker, whose cells the keeper's label
/// keeps off whether or not it is selected. Also returns the keeper label's first cell and width,
/// for the shade under it.
pub(super) fn label_grid(
    input: &ComposeInput,
    selected: Option<&str>,
    placed: &[&Placed],
    boxes: &[LabelBox],
    light: (&LabelBox, bool, &Marker),
    marker: Option<Marker>,
    (pic, cell, (cols, rows)): (&View, (i32, i32), (u16, u16)),
) -> (TextGrid, Option<(u16, u16, u16)>) {
    let view = input.view;
    let mut grid = TextGrid::new(cols, rows);
    draw_hud(
        &mut grid,
        &Hud {
            view,
            selected: selected.and_then(|id| view.ships.iter().find(|s| s.id == id)),
            rename: input.rename,
            notices: input.notices,
            now_ms: input.now_ms,
            offset_at: input.offset_at,
        },
    );
    let (now_ms, offset_at) = (input.now_ms, input.offset_at);
    // Before the marker's cells, which never cover text, so the island's name stays whole when
    // a ship by it is selected; below the lighthouse's own brackets, which would otherwise be
    // lost under it; before the ship labels, which keep clear of it as of any taken cell.
    let lit = light.2.cells(cell, (cols, rows));
    let named = view.keeper.as_ref().map(|k| {
        let words = keeper_label(k, now_ms, offset_at);
        let room = keeper_room(&words);
        island::put(&mut grid, pic, &words, room, cell, &lit)
    });
    if light.1 {
        let doing = view
            .keeper
            .as_ref()
            .map(|k| (k.name.as_str(), detail_lines(k, view, now_ms, offset_at)));
        let panel = doing
            .as_ref()
            .map(|(name, (one, two))| (*name, one.as_slice(), two.as_slice()));
        draw_lighthouse_panel(&mut grid, panel);
    }
    // Reserved before any label is placed, so every label keeps clear of the brackets.
    if let Some(marker) = marker {
        marker.reserve(&mut grid, cell);
    }
    let labels: Vec<Vec<Seg>> = placed
        .iter()
        .map(|p| ship_label(&view.ships[p.ship_idx], input.now_ms, input.offset_at))
        .collect();
    let chosen = placed
        .iter()
        .position(|p| Some(view.ships[p.ship_idx].id.as_str()) == selected);
    let sailing: Vec<bool> = placed.iter().map(|p| p.draw.fx.underway).collect();
    // While the keeper runs the lighthouse stands for it as a hull does for a ship, so ship labels
    // keep off the tower; a box past the last label is avoided and given no label.
    let mut boxes = boxes.to_vec();
    if named.is_some() {
        boxes.push(*light.0);
    }
    let marks = Marks {
        keep: chosen,
        sailing: &sailing,
        ..Marks::default()
    };
    place_labels_marked(&mut grid, &boxes, &labels, cell, marks);
    (grid, named)
}
