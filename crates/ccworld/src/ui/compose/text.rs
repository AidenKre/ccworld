//! The text layer of a frame: the top bar and panel, the label of each ship and of the keeper,
//! and the cells the selection marker keeps free of text.
//!
//! Must not know: pixels, the picture, how the text is drawn over it.

use super::ComposeInput;
use crate::ui::hud::{Hud, draw_hud, draw_lighthouse_panel};
use crate::ui::labels::{LabelBox, Marks, TextGrid, place_labels_marked};
use crate::ui::marker::Marker;
use crate::ui::ships::Placed;
use crate::ui::text::{Seg, detail_lines, keeper_label, ship_label};

/// The text layer: top bar and panel, one label per ship of `placed`, the keeper's by the
/// lighthouse at `light.0` while it runs, and the cells of `marker`, the brackets round the
/// selection, kept free of text. While `light.1` says the lighthouse is selected it has its panel.
pub(super) fn label_grid(
    input: &ComposeInput,
    selected: Option<&str>,
    placed: &[&Placed],
    boxes: &[LabelBox],
    light: (&LabelBox, bool),
    marker: Option<Marker>,
    (cell, (cols, rows)): ((i32, i32), (u16, u16)),
) -> TextGrid {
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
    if light.1 {
        let doing = view
            .keeper
            .as_ref()
            .map(|k| detail_lines(k, view, now_ms, offset_at).0);
        draw_lighthouse_panel(&mut grid, doing.as_deref());
    }
    // Reserved before any label is placed, so every label keeps clear of the brackets.
    if let Some(marker) = marker {
        marker.reserve(&mut grid, cell);
    }
    let mut labels: Vec<Vec<Seg>> = placed
        .iter()
        .map(|p| ship_label(&view.ships[p.ship_idx], input.now_ms, input.offset_at))
        .collect();
    let chosen = placed
        .iter()
        .position(|p| Some(view.ships[p.ship_idx].id.as_str()) == selected);
    let sailing: Vec<bool> = placed.iter().map(|p| p.draw.fx.underway).collect();
    let mut boxes = boxes.to_vec();
    let lamp = view.keeper.as_ref().map(|k| {
        boxes.push(*light.0);
        labels.push(keeper_label(k, now_ms, offset_at));
        boxes.len() - 1
    });
    let marks = Marks {
        keep: chosen,
        narrow: lamp,
        sailing: &sailing,
    };
    place_labels_marked(&mut grid, &boxes, &labels, cell, marks);
    grid
}
