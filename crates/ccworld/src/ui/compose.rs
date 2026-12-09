//! Assembles one terminal frame from the fleet: the harbour picture with the ships in their
//! slots, labels, selection corners, top bar and panel over it, centred in the window.
//!
//! Must not know: files, terminal bytes, how the picture itself is painted.

mod walk;

use ccworld_term::{Caps, Cell, Frame, Rgb, Style};

use crate::model::types::{FleetView, PlanLimit, Usage};
use crate::prefs::SeaIce;
use crate::render::octant::{Encoder, TextCell, overlay_text};
use crate::ui::frame::{Ring, line_colour};
use crate::ui::hud::{Hud, answer_lines, draw_answer, draw_hud, draw_lighthouse_panel};
use crate::ui::labels::{COLS, LabelBox, Marks, RESERVED, ROWS, TextGrid, place_labels_marked};
use crate::ui::rename::RenameState;
use crate::ui::ships::{Drawn, Harbour, Placed, ship_draws, spotlight_target};
use crate::ui::text::{OffsetAt, Seg, Tone, detail_lines, keeper_label, ship_label};
use crate::world::dory::Crews;
use crate::world::extent::{Rect, ship_reach};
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
/// Rows of the label grid the panel covers.
const PANEL_ROWS: i32 = 3;

/// How big a picture the window can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// 272 x 80 cells, labels at text scale 2.
    Fine,
    /// 136 x 40 cells.
    Coarse,
    /// Neither fits: only a message is shown.
    TooSmall,
}

/// The picture size for a window of `cols` x `rows` cells: fine needs twice the coarse size
/// and text scaling, coarse needs 136 x 40.
#[must_use]
pub fn fit(cols: u16, rows: u16, caps: Caps) -> Fit {
    if cols >= COLS * 2 && rows >= ROWS * 2 && caps.text_scale {
        Fit::Fine
    } else if cols >= COLS && rows >= ROWS {
        Fit::Coarse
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
        Tone::Pick => Rgb::new(255, 232, 150),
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
    /// One scene per pixel multiplier used so far.
    scenes: Vec<(i32, Scene)>,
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
    /// The lighthouse's cell of the walk in the last frame: its x and the second row, in
    /// picture pixels; `None` if no picture.
    lamp: Option<(i32, i32)>,
    /// Whether the lighthouse is marked as selected.
    light_selected: bool,
    /// The selection frame of the last frame; `None` when nothing in the picture is selected.
    ring: Option<Ring>,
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
    pub fn compose(&mut self, input: &ComposeInput, cols: u16, rows: u16, caps: Caps) -> Frame {
        self.positions.clear();
        self.berths.clear();
        self.unberthed = None;
        self.lamp = None;
        self.ring = None;
        let k: u16 = match fit(cols, rows, caps) {
            Fit::Fine => 2,
            Fit::Coarse => 1,
            Fit::TooSmall => return too_small(cols, rows),
        };
        let mut frame = blank(cols, rows);
        let origin = ((cols - COLS * k) / 2, (rows - ROWS * k) / 2);
        self.draw(input, k, &mut frame, origin);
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

    /// The lighthouse as the walk keys see it in the last frame: the lamp's x and the row
    /// beside the tower, in picture pixels; `None` when that frame had no picture.
    #[must_use]
    pub fn lighthouse(&self) -> Option<(i32, i32)> {
        self.lamp
    }

    /// Marks the lighthouse as selected, or not, from the next frame on: corners round it and
    /// its own panel. The caller leaves `ComposeInput::selected` empty while it is.
    pub fn select_lighthouse(&mut self, selected: bool) {
        self.light_selected = selected;
    }

    /// The cells the selection frame lay on in the last frame, if one was drawn.
    #[must_use]
    pub fn frame_ring(&self) -> Option<Ring> {
        self.ring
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
        self.scenes.first().map_or(0, |(_, s)| s.ice_shown())
    }

    /// Paints the picture and the text over it into `frame`, picture's top left at `origin`.
    fn draw(&mut self, input: &ComposeInput, k: u16, frame: &mut Frame, origin: (u16, u16)) {
        let view = input.view;
        let Drawn { placed, ghosts } = ship_draws(view, &mut self.harbour, input.t_ms);
        let sprites = with_crews(&mut self.harbour.crews, &placed, ghosts, input.t_ms);
        let scene = scene_for(&mut self.scenes, i32::from(k));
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
        let said = answer_rows(self.keeper_answer.as_deref());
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
        (self.berths, self.unberthed) = walk::cells(view, selected, &placed, &seen, &pic);
        let on_light = (&light, self.light_selected);
        let reach = if self.light_selected {
            Some(Rect {
                x0: light.x0,
                y0: light.top,
                x1: light.x1,
                y1: light.waterline,
            })
        } else {
            let at = |i: usize| (i, id_of(&placed[i]));
            let chosen = (0..placed.len())
                .map(at)
                .find(|&(i, id)| seen[i] && Some(id) == selected);
            chosen.map(|(i, _)| ship_reach(&pic, &sprites[i], &drawn[i], &[]))
        };
        let rows = (bar_rows.max(1), i32::from(ROWS) - PANEL_ROWS - 1);
        let ring = reach.map(|r| Ring::round(r, cell, rows));
        self.ring = ring;
        let mut grid = label_grid(input, selected, &labelled, &boxes, on_light, ring, cell);
        // Last, so that it is whole even where a label or a mark reached these rows.
        draw_answer(&mut grid, &said);
        if let Some(ring) = ring {
            ring.paint(canvas, cell, i32::from(k), line_colour(input.t_ms));
        }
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
        if iced {
            for glyph in cells.iter().filter(|t| t.ch != ' ' && t.ch != RESERVED) {
                let left = i32::from(glyph.col) * cell.0;
                let top = i32::from(glyph.row) * cell.1;
                let corner = (left + cell.0 - 1, top + cell.1 - 1);
                canvas.rect((left, top), corner, SHADE, ICE_TEXT_ALPHA);
            }
        }
        self.encoder.encode(canvas, frame, origin.0, origin.1);
        overlay_text(frame, canvas, &cells, k, origin.0, origin.1);
    }
}

/// The box of the lighthouse whose lamp is at `lamp`, with the keeper's label above it: the
/// rows under the island are the berths', and a full harbour leaves the words no room there.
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
fn answer_rows(answer: Option<&str>) -> Vec<String> {
    answer.map_or_else(Vec::new, |answer| answer_lines(answer, COLS))
}

/// Whether the middle of the hull of `d` is in picture `pic`. A ship less than half in, sailing
/// in or off, gets no label, corners, arrow-key stop or spotlight: a label would sit pinned to
/// the picture's edge beside a sliver of hull.
fn in_picture(pic: &View, d: &ShipDraw) -> bool {
    (0..pic.w).contains(&pic.to_screen(d.x, d.y).0)
}

/// The scene for pixel multiplier `k`, made on first use.
fn scene_for(scenes: &mut Vec<(i32, Scene)>, k: i32) -> &mut Scene {
    let at = scenes.iter().position(|(n, _)| *n == k).unwrap_or_else(|| {
        scenes.push((k, Scene::new(k)));
        scenes.len() - 1
    });
    &mut scenes[at].1
}

/// The text layer: top bar and panel, one label per ship of `placed`, the keeper's by the
/// lighthouse at `light.0` while it runs, and the cells of `ring`, the selection frame, kept
/// free of text. While `light.1` says the lighthouse is selected it has its panel.
fn label_grid(
    input: &ComposeInput,
    selected: Option<&str>,
    placed: &[&Placed],
    boxes: &[LabelBox],
    light: (&LabelBox, bool),
    ring: Option<Ring>,
    cell: (i32, i32),
) -> TextGrid {
    let view = input.view;
    let mut grid = TextGrid::new(COLS, ROWS);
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
    // Reserved before any label is placed: every label keeps clear of the frame, and a
    // label that cannot is cut, never the frame.
    if let Some(ring) = ring {
        ring.reserve(&mut grid);
    }
    let mut labels: Vec<Vec<Seg>> = placed
        .iter()
        .map(|p| ship_label(&view.ships[p.ship_idx], input.now_ms, input.offset_at))
        .collect();
    let chosen = placed
        .iter()
        .position(|p| Some(view.ships[p.ship_idx].id.as_str()) == selected);
    if let Some(name) = chosen.and_then(|i| labels[i].first_mut()) {
        name.1 = Tone::Pick;
    }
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
    let text = format!("window too small: need {COLS} x {ROWS}, have {cols} x {rows}");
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
