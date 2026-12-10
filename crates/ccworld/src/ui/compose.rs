//! Assembles one terminal frame from the fleet: the harbour picture with the ships in their
//! slots, labels, selection corners, top bar and panel over it, filling the whole window.
//!
//! Must not know: files, terminal bytes, how the picture itself is painted.

mod island;
mod walk;

use ccworld_term::{Cell, Frame, Rgb, Style};

use crate::model::types::{FleetView, PlanLimit, Usage};
use crate::prefs::SeaIce;
use crate::render::octant::{Encoder, TextCell, overlay_text};
use crate::ui::cold::chill;
use crate::ui::hud::{Hud, answer_lines, draw_answer, draw_hud, draw_lighthouse_panel};
use crate::ui::labels::{
    LabelBox, MIN_COLS, MIN_ROWS, Marks, PANEL_ROWS, TextGrid, corners, place_labels_marked,
};
use crate::ui::rename::RenameState;
use crate::ui::ships::{Drawn, Harbour, Placed, ship_draws, spotlight_target};
use crate::ui::text::{OffsetAt, Seg, Tone, detail_lines, keeper_label, ship_label};
use crate::world::canvas::Canvas;
use crate::world::dory::Crews;
use crate::world::fixed::fx;
use crate::world::fleet_draw::ShipDraw;
use crate::world::geo::View;
use crate::world::ice::ICE_FULL;
use crate::world::layout::ROWS as ROWS_OF_SHIPS;
use crate::world::pulse::{lighthouse_box, paint_pulse};
use crate::world::scene::{Scene, SceneInput};

/// The window background.
const BLACK: Rgb = Rgb::new(0, 0, 0);
/// What the top bar and panel rows of the picture are darkened toward.
const SHADE: Rgb = Rgb::new(8, 10, 16);
/// Opacity of the shade over the top bar row.
const BAR_ALPHA: u16 = 184;
/// Opacity of the shade over the three panel rows.
const PANEL_ALPHA: u16 = 220;
/// Opacity of the shade under label text while there is sea ice: over the pale ice the quiet
/// tone reached only 2.7:1, and this brings the worst case above 4:1.
const ICE_TEXT_ALPHA: u16 = 96;
/// Opacity of the shade under the keeper's label, which stands on snow and houses: there the
/// text tone reached only 3.9:1 on the halved picture, and this brings it above 7:1.
const ISLAND_TEXT_ALPHA: u16 = 96;

/// Whether the window can hold the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// At least 136 x 40 cells: the picture fills the window, whatever its size.
    Fits,
    /// Smaller: only a message is shown.
    TooSmall,
}

/// Whether a window of `cols` x `rows` cells holds the picture, which needs 136 x 40.
#[must_use]
pub fn fit(cols: u16, rows: u16) -> Fit {
    if cols >= MIN_COLS && rows >= MIN_ROWS {
        Fit::Fits
    } else {
        Fit::TooSmall
    }
}

/// The colour a tone is drawn in.
#[must_use]
pub fn tone_rgb(t: Tone) -> Rgb {
    match t {
        Tone::Text => Rgb::new(214, 222, 232),
        Tone::Bright => Rgb::new(240, 244, 250),
        Tone::Quiet => Rgb::new(176, 184, 198),
        Tone::Dim => Rgb::new(140, 150, 164),
        Tone::Alert => Rgb::new(255, 196, 92),
        Tone::Danger => Rgb::new(255, 96, 80),
        Tone::Good => Rgb::new(140, 220, 160),
    }
}

/// Everything one frame is made from.
pub struct ComposeInput<'a> {
    /// The fleet to show.
    pub view: &'a FleetView,
    /// Id of the selected session, if any.
    pub selected: Option<&'a str>,
    /// The rename editor, when open.
    pub rename: Option<&'a RenameState>,
    /// Short messages for the top row.
    pub notices: &'a [String],
    /// Now, in milliseconds since the epoch.
    pub now_ms: u64,
    /// UTC offset at an epoch second.
    pub offset_at: OffsetAt<'a>,
    /// Animation clock in milliseconds, for the picture.
    pub t_ms: u64,
    /// Which plan limit the sea ice follows.
    pub sea_ice: SeaIce,
}

/// The share of the chosen limit used, 0 to 1000, for the sea ice: full once a plan limit is
/// hit, nothing while usage is unknown or the chosen window does not exist. `Auto` follows
/// the 5-hour window and falls back to the 7-day one for plans without it.
#[must_use]
pub fn ice_share(usage: Option<&Usage>, plan_limit: Option<&PlanLimit>, choice: SeaIce) -> u16 {
    if plan_limit.is_some() {
        return ICE_FULL;
    }
    let Some(u) = usage else { return 0 };
    let window = match choice {
        SeaIce::Auto => u.five_hour.as_ref().or(u.seven_day.as_ref()),
        SeaIce::FiveHour => u.five_hour.as_ref(),
        SeaIce::SevenDay => u.seven_day.as_ref(),
    };
    window.map_or(0, |w| {
        u16::try_from(w.used_pct.min(100) * 10).unwrap_or(ICE_FULL)
    })
}

/// Builds frames and remembers where each ship was drawn.
#[derive(Debug, Default)]
pub struct Composer {
    /// The scene of the window size last drawn, with that size; replaced when the size changes,
    /// so dragging a window edge never keeps one scene per size passed through.
    scene: Option<((u16, u16), Scene)>,
    /// Which slot each session holds and when its effects began.
    harbour: Harbour,
    /// (id, x, y) of the spotlight spot of every placed ship in the picture, in picture
    /// pixels.
    positions: Vec<(String, i32, i32)>,
    /// (id, x, row y) of each ship of `positions`, by the slot it holds, in picture pixels.
    berths: Vec<(String, i32, i32)>,
    /// (id, x, row y) of the selected ship when it is not in the picture: the slot it holds,
    /// or the last of its zone, from where the walk keys start.
    unberthed: Option<(String, i32, i32)>,
    /// Turns the picture into cells, working out again only the cells that changed: doing
    /// every cell was most of a frame's cost.
    encoder: Encoder,
    /// The lamp's x and the second row, in picture pixels, in the last frame; `None` if no
    /// picture.
    lamp: Option<(i32, i32)>,
    /// Whether the lighthouse is marked as selected.
    light_selected: bool,
    /// When the lighthouse was last pressed, on the animation clock.
    pressed_ms: Option<u64>,
    /// The keeper's answer while it shows.
    keeper_answer: Option<String>,
}

/// The ships the scene draws, `placed` then `ghosts`, with their dories at `t_ms`. Ghosts go
/// last, so the boxes the scene returns start with `placed`'s, in order. A ghost is marked
/// underway first, as it is sailing: that stows its dories instead of letting it keep a crew.
fn with_crews(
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

impl Composer {
    /// A composer that has drawn nothing yet.
    #[must_use]
    pub fn new() -> Composer {
        Composer::default()
    }

    /// The frame for `input` in a `cols` x `rows` window.
    pub fn compose(&mut self, input: &ComposeInput, cols: u16, rows: u16) -> Frame {
        self.positions.clear();
        self.berths.clear();
        self.unberthed = None;
        self.lamp = None;
        if fit(cols, rows) == Fit::TooSmall {
            return too_small(cols, rows);
        }
        let mut frame = blank(cols, rows);
        self.draw(input, &mut frame);
        frame
    }

    /// The spot of each placed ship in the last frame as (id, x, y) in picture pixels; ships
    /// sailing off, and ships less than half in the picture, are not in it.
    #[must_use]
    pub fn positions(&self) -> &[(String, i32, i32)] {
        &self.positions
    }

    /// (id, x, row y) of every ship drawn in the last frame, in picture pixels, by the slot it
    /// holds: where it lies, or where it is sailing to. The walk keys move over these.
    #[must_use]
    pub fn berths(&self) -> &[(String, i32, i32)] {
        &self.berths
    }

    /// The selected ship of the last frame when it was not in the picture, with the slot it
    /// holds or else the last of its zone; `None` when it was in the picture or none was
    /// selected.
    #[must_use]
    pub fn unberthed(&self) -> Option<&(String, i32, i32)> {
        self.unberthed.as_ref()
    }

    /// The lamp's x and the row beside the tower in the last frame, in picture pixels; `None`
    /// when that frame had no picture. The walk keys do not use it: the lighthouse is no cell.
    #[must_use]
    pub fn lighthouse(&self) -> Option<(i32, i32)> {
        self.lamp
    }

    /// Marks the lighthouse as selected, or not, from the next frame on: corners round it and
    /// its own panel. The caller leaves `ComposeInput::selected` empty while it is.
    pub fn select_lighthouse(&mut self, selected: bool) {
        self.light_selected = selected;
    }

    /// Shows the keeper's answer, or nothing, from the next frame on: on rows of its own under
    /// the top bar, where nothing the bar holds can cut it.
    pub fn say_keeper(&mut self, answer: Option<String>) {
        self.keeper_answer = answer;
    }

    /// Sends a ring of light out from the lamp, starting at `t_ms` on the animation clock.
    pub fn press_lighthouse(&mut self, t_ms: u64) {
        self.pressed_ms = Some(t_ms);
    }

    /// The share of sea ice the last frame drew, for tests of what the app feeds in.
    #[cfg(test)]
    pub(crate) fn ice_shown(&self) -> u16 {
        self.scene.as_ref().map_or(0, |(_, s)| s.ice_shown())
    }

    /// Paints the picture and the text over it into `frame`, which the picture fills.
    fn draw(&mut self, input: &ComposeInput, frame: &mut Frame) {
        let view = input.view;
        let size = (frame.cols(), frame.rows());
        let scene = scene_for(&mut self.scene, size);
        // Before the ships move: a new size snaps them to their slots instead of sailing them.
        self.harbour.resize(scene.view());
        let Drawn { mut placed, ghosts } = ship_draws(view, &mut self.harbour, input.t_ms);
        chill(&mut placed, view, input.now_ms);
        self.harbour.bands.note(&placed, view);
        let sprites = with_crews(&mut self.harbour.crews, &placed, ghosts, input.t_ms);
        let cell = scene.view().label_cell();
        let seen: Vec<bool> = placed
            .iter()
            .map(|p| in_picture(scene.view(), &p.draw))
            .collect();
        let id_of = |p: &Placed| view.ships[p.ship_idx].id.as_str();
        // A selection that is not in the picture stays selected: the panel names it, and it gets
        // no corners as it has no box. Moving the marks to another ship would make Enter act on
        // a ship the screen does not name.
        let selected = input.selected;
        let lit = |i: usize| placed.iter().zip(&seen).any(|(p, s)| *s && p.ship_idx == i);
        // The scene wants an index into the ships it draws, not into `view.ships`.
        let spotlight = spotlight_target(view, selected, lit)
            .and_then(|i| placed.iter().position(|p| p.ship_idx == i));
        let share = ice_share(view.usage.as_ref(), view.plan_limit.as_ref(), input.sea_ice);
        let drawn = scene
            .paint(&SceneInput {
                t_ms: input.t_ms,
                ships: &sprites,
                spotlight,
                alarm: view.plan_limit.is_some(),
                ice: share,
            })
            .1;
        // After the paint, so the shade follows the ice drawn in this frame, not the last one.
        let iced = scene.ice_shown() > 0;
        let (pic, lamp) = (*scene.view(), scene.lamp());
        let row = scene.view().to_screen(0, fx(ROWS_OF_SHIPS[1])).1;
        self.lamp = Some((lamp.0, row));
        let light = light_box(&pic, lamp);
        let canvas = scene.frame_mut();
        if let Some(at) = self.pressed_ms {
            paint_pulse(canvas, &pic, lamp, input.t_ms.saturating_sub(at));
        }
        let (w, h) = (canvas.width(), canvas.height());
        let said = answer_rows(self.keeper_answer.as_deref(), size.0);
        let bar_rows = 1 + i32::try_from(said.len()).unwrap_or(0);
        canvas.rect((0, 0), (w - 1, bar_rows * cell.1 - 1), SHADE, BAR_ALPHA);
        canvas.rect(
            (0, h - PANEL_ROWS * cell.1),
            (w - 1, h - 1),
            SHADE,
            PANEL_ALPHA,
        );
        let in_view = || placed.iter().zip(&drawn).zip(&seen).filter(|(_, s)| **s);
        let (labelled, boxes): (Vec<&Placed>, Vec<LabelBox>) = in_view()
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
            .unzip();
        self.positions = in_view()
            .map(|((p, d), _)| (id_of(p).to_owned(), d.spot.0, d.spot.1))
            .collect();
        (self.berths, self.unberthed) =
            walk::cells(view, selected, &placed, &seen, &pic, &self.harbour.layout);
        let on_light = (&light, self.light_selected);
        let (mut grid, named) = label_grid(
            input,
            selected,
            &labelled,
            &boxes,
            on_light,
            (&pic, cell, size),
        );
        // Last, so that it is whole even where a label or a mark reached these rows.
        draw_answer(&mut grid, &said);
        let cells: Vec<TextCell> = grid
            .cells()
            .into_iter()
            .map(|(col, row, ch, tone)| TextCell {
                col,
                row,
                ch,
                fg: tone_rgb(tone),
                bold: tone.is_bold(),
            })
            .collect();
        shade_text(canvas, &cells, cell, (named, iced));
        self.encoder.encode(canvas, frame, 0, 0);
        overlay_text(frame, canvas, &cells, 1, 0, 0);
    }
}

/// Darkens the picture under the text `cells` of `cell` pixels: a band under the keeper's label
/// where `named.0` puts it, and while `named.1` says there is sea ice, each other glyph's cell.
fn shade_text(canvas: &mut Canvas, cells: &[TextCell], cell: (i32, i32), named: Named) {
    let (named, iced) = named;
    let on_name = |t: &TextCell| {
        named.is_some_and(|(col, row, len)| t.row == row && (col..col + len).contains(&t.col))
    };
    if let Some((col, row, len)) = named {
        let (left, top) = (i32::from(col) * cell.0, i32::from(row) * cell.1);
        let corner = (left + i32::from(len) * cell.0 - 1, top + cell.1 - 1);
        canvas.rect((left, top), corner, SHADE, ISLAND_TEXT_ALPHA);
    }
    if iced {
        for glyph in cells.iter().filter(|t| t.ch != ' ' && !on_name(t)) {
            let left = i32::from(glyph.col) * cell.0;
            let top = i32::from(glyph.row) * cell.1;
            let corner = (left + cell.0 - 1, top + cell.1 - 1);
            canvas.rect((left, top), corner, SHADE, ICE_TEXT_ALPHA);
        }
    }
}

/// The keeper label's first cell and width while it runs, and whether there is sea ice.
type Named = (Option<(u16, u16, u16)>, bool);

/// The box of the lighthouse whose lamp is at `lamp`, for the corners round it.
fn light_box(pic: &View, lamp: (i32, i32)) -> LabelBox {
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
fn answer_rows(answer: Option<&str>, cols: u16) -> Vec<String> {
    answer.map_or_else(Vec::new, |answer| answer_lines(answer, cols))
}

/// Whether the middle of the hull of `d` is in picture `pic`. A ship less than half in, sailing
/// in or off, gets no label, corners, arrow-key stop or spotlight: a label would sit pinned to
/// the picture's edge beside a sliver of hull.
fn in_picture(pic: &View, d: &ShipDraw) -> bool {
    (0..pic.w).contains(&pic.to_screen(d.x, d.y).0)
}

/// The scene of a window `size` in cells, built when there is none or it was for another size.
fn scene_for(held: &mut Option<((u16, u16), Scene)>, size: (u16, u16)) -> &mut Scene {
    let current = held.take().filter(|(was, _)| *was == size);
    let (_, scene) = held
        .insert(current.unwrap_or_else(|| (size, Scene::for_view(View::sized(size.0, size.1)))));
    scene
}

/// The text layer: top bar and panel, the keeper's label across the island of picture `pic`
/// while it runs, one label per ship of `placed`, and corners on `selected`, or round the
/// lighthouse at `light.0` with its panel while `light.1` says it is selected. Also returns the
/// keeper label's first cell and width, for the shade under it.
fn label_grid(
    input: &ComposeInput,
    selected: Option<&str>,
    placed: &[&Placed],
    boxes: &[LabelBox],
    light: (&LabelBox, bool),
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
    // Before the corners, which may cut it but stay visible, and before the ship labels, which
    // keep clear of it as of any taken cell.
    let named = view
        .keeper
        .as_ref()
        .map(|k| island::put(&mut grid, pic, &keeper_label(k, now_ms, offset_at), cell));
    if light.1 {
        let doing = view
            .keeper
            .as_ref()
            .map(|k| detail_lines(k, view, now_ms, offset_at).0);
        draw_lighthouse_panel(&mut grid, doing.as_deref());
        corners(&mut grid, light.0, cell);
    }
    let labels: Vec<Vec<Seg>> = placed
        .iter()
        .map(|p| ship_label(&view.ships[p.ship_idx], input.now_ms, input.offset_at))
        .collect();
    let chosen = placed
        .iter()
        .position(|p| Some(view.ships[p.ship_idx].id.as_str()) == selected);
    // The brackets go down first so every label treats their cells as taken and keeps clear of
    // them: a label a person has to read wins over no mark, and the selection stays visible.
    if let Some(b) = chosen.and_then(|i| boxes.get(i)) {
        corners(&mut grid, b, cell);
    }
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

/// An all-black window.
fn blank(cols: u16, rows: u16) -> Frame {
    let style = Style {
        fg: tone_rgb(Tone::Text),
        bg: BLACK,
        bold: false,
    };
    Frame::new(cols, rows, Cell::Glyph { ch: ' ', style })
}

/// A black window with the size message on its middle row.
fn too_small(cols: u16, rows: u16) -> Frame {
    let mut frame = blank(cols, rows);
    let text = format!("window too small: need {MIN_COLS} x {MIN_ROWS}, have {cols} x {rows}");
    let len = u16::try_from(text.len()).unwrap_or(u16::MAX);
    let start = cols.saturating_sub(len) / 2;
    let style = Style {
        fg: tone_rgb(Tone::Text),
        bg: BLACK,
        bold: false,
    };
    for (col, ch) in (start..cols).zip(text.chars()) {
        frame.set(col, rows / 2, Cell::Glyph { ch, style });
    }
    frame
}

#[cfg(test)]
mod tests;
