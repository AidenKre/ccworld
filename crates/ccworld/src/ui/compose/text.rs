//! The text layer of a frame: the top bar and panel, the label of each ship and of the keeper,
//! and the cells the selection marker keeps free of text. It is made in two steps: a [`TextPlan`]
//! of the words and cells, and the grid written from it, so that a frame whose plan is the last
//! one's keeps the grid it has.
//!
//! Must not know: pixels beyond where the island's middle falls, how the text is drawn over it.

mod part;

use super::parts::text_cells;
use super::{ComposeInput, island};
use crate::render::octant::TextCell;
use crate::ui::hud::{Hud, HudWords, draw_answer, draw_lighthouse_panel, hud_words, put_hud};
use crate::ui::labels::{LabelAnchor, LabelSpot, TextGrid, place_spots, spot_of, widen};
use crate::ui::marker::Marker;
use crate::ui::ships::Placed;
use crate::ui::text::{Seg, cells, detail_lines, keeper_label, keeper_room, ship_label};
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

/// Whether the panel's key hint names the porthole's key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PortholeHint {
    /// The terminal cannot open one.
    #[default]
    Unnamed,
    /// It can.
    Named,
}

/// The panel rows of the lighthouse while it is selected.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Panel {
    /// The lighthouse is not selected: the panel is the HUD's.
    Off,
    /// Selected with no keeper running.
    Idle,
    /// Selected with the keeper's session's name and two lines.
    Keeper(String, Vec<Seg>, Vec<Seg>),
}

/// Everything the text layer is written from, as words and cells. Every input of the layer is a
/// field, already worked into the words it gives or the cells it reaches (the time into the
/// ages and the countdowns, the pictures into the cells of the labels and brackets), so two
/// plans that are equal write the same cells, and a frame whose plan is the last one's needs no
/// writing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TextPlan {
    /// Columns and rows of the grid.
    size: (u16, u16),
    /// The top bar and panel.
    hud: HudWords,
    /// The label of each ship in the picture.
    labels: Vec<Vec<Seg>>,
    /// The cells each label hangs from.
    spots: Vec<LabelSpot>,
    /// The label drawn last, over the rest.
    chosen: Option<usize>,
    /// The keeper's label with the cell the island gives it and the room it is placed by.
    keeper: Option<(Vec<Seg>, (u16, u16), usize)>,
    /// The cells of the lighthouse's brackets, which the keeper's label keeps off.
    lit: Vec<(u16, u16)>,
    /// The lighthouse's panel rows.
    panel: Panel,
    /// The cells of the selection marker, kept free of text.
    reserved: Vec<(u16, u16)>,
    /// The rows of the keeper's answer.
    said: Vec<String>,
}

/// The plan of the text layer for `input` in a window of `size` cells: top bar and panel, the
/// keeper's label across the island of picture `pic` while it runs, one label per ship of
/// `placed`, the cells of `marker`, the brackets round the selection, kept free of text, and
/// the rows of the keeper's answer. While `light.0` says the lighthouse is selected it has its
/// panel; `light.1` is the lighthouse's own marker, whose cells the keeper's label keeps off
/// whether or not it is selected.
pub(super) fn plan_text(
    input: &ComposeInput,
    selected: Option<&str>,
    (placed, anchors): (&[&Placed], &[LabelAnchor]),
    light: (bool, &Marker),
    marker: Option<Marker>,
    (pic, cell, size): (&View, (i32, i32), (u16, u16)),
    said: &[String],
) -> TextPlan {
    let view = input.view;
    let hud = hud_words(
        &Hud {
            view,
            selected: selected.and_then(|id| view.ships.iter().find(|s| s.id == id)),
            rename: input.rename,
            notices: input.notices,
            now_ms: input.now_ms,
            local: input.local,
        },
        size.0,
        size.1,
    );
    let labels: Vec<Vec<Seg>> = placed
        .iter()
        .map(|p| ship_label(&view.ships[p.ship_idx], input.now_ms))
        .collect();
    let chosen = placed
        .iter()
        .position(|p| Some(view.ships[p.ship_idx].id.as_str()) == selected);
    let mut spots: Vec<LabelSpot> = anchors.iter().map(|a| spot_of(a, cell, size)).collect();
    let keeper = view.keeper.as_ref().map(|k| {
        let words = keeper_label(k, input.now_ms);
        let room = keeper_room(&words);
        let room_cells = u16::try_from(room).unwrap_or(u16::MAX);
        (words, island::spot(pic, room_cells, cell, size.0), room)
    });
    let panel = match (light.0, view.keeper.as_ref()) {
        (false, _) => Panel::Off,
        (true, None) => Panel::Idle,
        (true, Some(k)) => {
            let (one, two) = detail_lines(k, view, input.now_ms, input.local);
            Panel::Keeper(k.name.clone(), one, two)
        }
    };
    let lit = light.1.cells(cell, size);
    let reserved = marker.map_or_else(Vec::new, |m| m.cells(cell, size));
    // A name runs on only where nothing drawn after it would cut it or be hidden by it.
    let island = keeper.as_ref().map(|(words, (col, row), room)| {
        let room = u16::try_from(*room).unwrap_or(u16::MAX);
        let len = u16::try_from(cells(words)).unwrap_or(u16::MAX);
        (*col, island::below(&lit, *col, room, *row), len)
    });
    widen(&mut spots, &labels, size.0, &reserved, island);
    TextPlan {
        size,
        hud,
        labels,
        spots,
        chosen,
        keeper,
        lit,
        panel,
        reserved,
        said: said.to_vec(),
    }
}

impl TextPlan {
    /// Words the panel's key hints for what the terminal can do: [`HudWords::offer_porthole`]
    /// and, where `says_where`, [`HudWords::say_where`].
    pub(super) fn word_keys(&mut self, porthole: PortholeHint, says_where: bool) {
        self.hud.offer_porthole(porthole == PortholeHint::Named);
        if says_where {
            self.hud.say_where();
        }
    }
}

/// Writes the text layer of `plan` into `grid`, which it empties and sizes first. The keeper
/// label's first cell and width are returned, for the shade under it. The composer hands in the
/// one grid it keeps between frames, so a frame blanks only the cells the last one wrote.
pub(super) fn write_text(grid: &mut TextGrid, plan: &TextPlan) -> Option<(u16, u16, u16)> {
    grid.reset(plan.size.0, plan.size.1);
    put_hud(grid, &plan.hud);
    place_spots(grid, &plan.spots, &plan.labels, plan.chosen);
    // After the ship labels, which may lie over the island, so its name is never cut; below the
    // lighthouse's own brackets, which would otherwise be lost under it.
    let named = plan
        .keeper
        .as_ref()
        .map(|(words, at, room)| island::put_at(grid, *at, words, *room, &plan.lit));
    match &plan.panel {
        Panel::Off => {}
        Panel::Idle => draw_lighthouse_panel(grid, None),
        Panel::Keeper(name, one, two) => {
            draw_lighthouse_panel(grid, Some((name.as_str(), one.as_slice(), two.as_slice())));
        }
    }
    // After the labels, so that it takes only the cells no text holds: a label is never cut by it.
    for &(col, row) in &plan.reserved {
        grid.reserve(col, row);
    }
    // Last, so that it is whole even where a label reached these rows.
    draw_answer(grid, &plan.said);
    named
}

/// The text layer of the last frame: its plan, and the keeper label's cells it wrote. A frame
/// whose plan equals it writes nothing, and one that differs only in the top bar and in the words
/// of some ship labels writes only those.
#[derive(Debug, Default)]
pub(super) struct TextKept {
    /// The plan the composer's grid holds the cells of; `None` before the first frame.
    plan: Option<TextPlan>,
    /// What [`write_text`] returned for it.
    named: Option<(u16, u16, u16)>,
    /// Whether the last frame kept the grid.
    hit: bool,
    /// Whether [`TextKept::same`] says no whatever the plan, so that a test has a composer that
    /// writes all its text over the picture to compare with.
    #[cfg(test)]
    pub(super) full: bool,
    /// Whether the last frame wrote only the labels that changed.
    #[cfg(test)]
    patched: bool,
}

impl TextKept {
    /// Brings `grid` and the cell list `out` to `plan`, writing the grid only when `plan` is not
    /// the last one's, and then only the top bar and the labels that changed when it can. `prev`
    /// is the list of the last frame, which is the grid's then. Returns the keeper label's first
    /// cell and width.
    pub(super) fn bring(
        &mut self,
        grid: &mut TextGrid,
        plan: TextPlan,
        prev: &[TextCell],
        out: &mut Vec<TextCell>,
    ) -> Option<(u16, u16, u16)> {
        let same = self.plan.as_ref() == Some(&plan);
        self.hit = same;
        if same {
            out.clear();
            out.extend_from_slice(prev);
        } else {
            let patched = self
                .plan
                .as_ref()
                .is_some_and(|old| part::patch(grid, old, &plan));
            if !patched {
                self.named = write_text(grid, &plan);
            }
            #[cfg(test)]
            {
                self.patched = patched;
            }
            self.plan = Some(plan);
            text_cells(grid, out);
        }
        self.named
    }

    /// Whether the last frame's text is the one before's, so that a frame drawn into the one
    /// before still shows it.
    pub(super) fn same(&self) -> bool {
        #[cfg(test)]
        let held_back = self.full;
        #[cfg(not(test))]
        let held_back = false;
        self.hit && !held_back
    }

    /// Whether the last frame kept the grid.
    #[cfg(test)]
    pub(super) fn hit(&self) -> bool {
        self.hit
    }

    /// Whether the last frame wrote only the labels that changed.
    #[cfg(test)]
    pub(super) fn patched(&self) -> bool {
        self.patched
    }
}

/// Writes the text layer into `grid` as [`plan_text`] says, with no answer rows.
#[cfg(test)]
pub(super) fn label_grid(
    grid: &mut TextGrid,
    input: &ComposeInput,
    selected: Option<&str>,
    placed: (&[&Placed], &[LabelAnchor]),
    light: (bool, &Marker),
    marker: Option<Marker>,
    at: (&View, (i32, i32), (u16, u16)),
) -> Option<(u16, u16, u16)> {
    write_text(
        grid,
        &plan_text(input, selected, placed, light, marker, at, &[]),
    )
}
