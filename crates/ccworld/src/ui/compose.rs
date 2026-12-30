//! Assembles one terminal frame from the fleet: the harbour picture with the ships in their
//! slots, labels, the selection marker, top bar and panel over it, filling the whole window.
//!
//! Must not know: files, terminal bytes, how the picture itself is painted.

mod afloat;
mod bars;
mod fair;
mod frames;
mod island;
mod owls;
mod parts;
mod shown;
mod text;
mod walk;
mod wharfmen;
mod window;

use ccworld_term::{Frame, Rgb};

use crate::model::types::{FleetView, PlanLimit, Usage};
use crate::prefs::{ICE_START_MAX, SeaIce};
use crate::render::octant::{Encoder, Over, TextCell};
use crate::ui::cold::chill;
use crate::ui::labels::{LabelAnchor, MIN_COLS, MIN_ROWS, TextGrid};
use crate::ui::marker::{self, Marker};
use crate::ui::rename::RenameState;
use crate::ui::ships::{Drawn, Harbour, Placed, ship_draws, spotlight_target};
use crate::ui::text::{LocalTime, Tone};
use crate::world::backdrop::FULL_DENSITY_PIXELS;
use crate::world::fixed::fx;
use crate::world::geo::View;
use crate::world::ice::{Creep, ICE_FULL};
use crate::world::layout::ROWS as ROWS_OF_SHIPS;
use crate::world::mark::{Mark, Marks, Part};
use crate::world::pulse::{lighthouse_body, paint_pulse};
use crate::world::scene::{Scene, SceneInput};
use crate::world::snowfall::Snow;
use crate::world::things::racks::Catch;
use bars::Bars;
use frames::{Snowing, Trace, ring_age};
use parts::{answer_rows, finish_picture, in_picture, selected_body, with_crews};
use shown::Enter;
#[cfg(test)]
use text::label_grid;
use text::{PortholeHint, TextKept, anchor, plan_text};
use window::{blank, scene_for, too_small};

/// How long before a sea step its sea is painted: over the 200 ms between ticks, so that the
/// frame before the step does that work and the frame that shows it does not.
const SEA_LEAD_MS: u64 = 300;

/// How far ahead the sea of `view` is painted: `SEA_LEAD_MS` for a picture of up to
/// `FULL_DENSITY_CELLS` cells, where the frame that turns the step would otherwise pass the
/// budget of 10 ms (docs/decisions/0168); none above, where a step's ticks already take more
/// than a frame and one tick that paints, lays and rebases is less work than two.
fn sea_lead_ms(view: &View) -> u64 {
    let pixels = u64::try_from(view.w).unwrap_or(0) * u64::try_from(view.h).unwrap_or(0);
    if pixels <= FULL_DENSITY_PIXELS {
        SEA_LEAD_MS
    } else {
        0
    }
}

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
    /// The local time zone.
    pub local: LocalTime<'a>,
    /// Animation clock in milliseconds, for the picture.
    pub t_ms: u64,
    /// Which plan limit the sea ice follows.
    pub sea_ice: SeaIce,
    /// The share of that limit used, in percent, at which the sea ice starts to form.
    pub ice_start: u8,
}

/// The sea ice for the chosen limit, 0 to 1000: nothing while the share used is at most
/// `start` percent, full at 100, and in proportion between them (docs/decisions/0085); full
/// once a plan limit is hit, nothing while usage is unknown or the chosen window does not
/// exist. `Auto` follows the 5-hour window and falls back to the 7-day one for plans without
/// it. A `start` of 100 or more is taken as 99.
#[must_use]
pub fn ice_share(
    usage: Option<&Usage>,
    plan_limit: Option<&PlanLimit>,
    choice: SeaIce,
    start: u8,
) -> u16 {
    if plan_limit.is_some() {
        return ICE_FULL;
    }
    let Some(u) = usage else { return 0 };
    let window = match choice {
        SeaIce::Auto => u.five_hour.as_ref().or(u.seven_day.as_ref()),
        SeaIce::FiveHour => u.five_hour.as_ref(),
        SeaIce::SevenDay => u.seven_day.as_ref(),
    };
    let start = u32::from(start.min(ICE_START_MAX));
    window.map_or(0, |w| {
        let over = w.used_pct.min(100).saturating_sub(start);
        u16::try_from(over * u32::from(ICE_FULL) / (100 - start)).unwrap_or(ICE_FULL)
    })
}

/// The sea ice `input` asks for, before the first ice of a start has grown in.
fn asked_share(input: &ComposeInput) -> u16 {
    let usage = input.view.usage.as_ref();
    let limit = input.view.plan_limit.as_ref();
    ice_share(usage, limit, input.sea_ice, input.ice_start)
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
    /// pixels: also where the walk keys see each ship.
    positions: Vec<(String, i32, i32)>,
    /// (id, x, y) of the selected ship when it is not in the picture: the slot it holds, or
    /// the last of its zone, from where the walk keys start.
    unberthed: Option<(String, i32, i32)>,
    /// The dories of the last frame that nothing covers.
    afloat: afloat::Shown,
    /// Turns the picture into cells, working out again only the cells that changed: doing
    /// every cell was most of a frame's cost.
    encoder: Encoder,
    /// The lamp's x and the second row, in picture pixels, in the last frame; `None` if no
    /// picture.
    lamp: Option<(i32, i32)>,
    /// Whether the lighthouse is marked as selected.
    light_selected: bool,
    /// The selection marker of the last frame; `None` when nothing in the picture is selected.
    marker: Option<Marker>,
    /// When the lighthouse was last pressed, on the animation clock.
    pressed_ms: Option<u64>,
    /// The keeper's answer while it shows.
    keeper_answer: Option<String>,
    /// Who is told where each part of a frame ends.
    marks: Marks,
    /// Whether the panel offers where a session runs instead of a switch to it.
    enter: Enter,
    /// Which snow falls.
    snow: Snow,
    /// Whether the key hint names the porthole.
    porthole_hint: PortholeHint,
    /// What the fish rack shows.
    catch: Catch,
    /// What a snow frame works from, left by the last whole compose.
    snowing: Snowing,
    /// How the first ice of a start grows in.
    creep: Creep,
    /// The text layer, kept between frames: a frame blanks the cells the last one wrote and
    /// writes its own, and never allocates the window's 136,000 cells again.
    text_grid: TextGrid,
    /// The buffer the next frame's text cells are listed into: `snowing` holds the last
    /// frame's, and the two swap when a frame ends.
    text_spare: Vec<TextCell>,
    /// The plan the text grid holds the cells of: a frame with the same plan writes none.
    text_kept: TextKept,
    /// Whether the last compose drew into the frame it was handed.
    #[cfg(test)]
    reused: bool,
    /// Whether to paint the bars onto the canvas in the reference frames.
    #[cfg(test)]
    force_painted_bars: bool,
}

impl Composer {
    /// A composer that has drawn nothing yet.
    #[must_use]
    pub fn new() -> Composer {
        Composer::default()
    }

    /// Has the first ice of this start grow in from nothing instead of appearing at once.
    #[must_use]
    pub fn creeping(mut self) -> Composer {
        self.creep = Creep::Waiting;
        self
    }

    /// The frame for `input` in a `cols` x `rows` window.
    pub fn compose(&mut self, input: &ComposeInput, cols: u16, rows: u16) -> Frame {
        self.compose_snowed(input, input.t_ms, cols, rows)
    }

    /// [`Composer::compose`] with the drifting snow at `snow_ms` on the animation clock while
    /// all else is at `input.t_ms`: what [`Composer::snow_frame`] must give.
    pub fn compose_snowed(
        &mut self,
        input: &ComposeInput,
        snow_ms: u64,
        cols: u16,
        rows: u16,
    ) -> Frame {
        self.compose_snowed_into(input, snow_ms, cols, rows, None)
    }

    /// [`Composer::compose_snowed`] that draws into `held` instead of a new frame, writing only
    /// what differs from it. `held` is the frame this composer composed last, with any snow
    /// frames drawn into it since and nothing else written to it (docs/decisions/0155), or
    /// `None`. It is not used when it is of another size or has a cell kept out of its word.
    pub fn compose_snowed_into(
        &mut self,
        input: &ComposeInput,
        snow_ms: u64,
        cols: u16,
        rows: u16,
        held: Option<Frame>,
    ) -> Frame {
        self.snowing.stop();
        self.positions.clear();
        self.unberthed = None;
        self.afloat.clear();
        self.lamp = None;
        self.marker = None;
        #[cfg(test)]
        {
            self.reused = false;
        }
        if fit(cols, rows) == Fit::TooSmall {
            return too_small(cols, rows);
        }
        let held = held.filter(|f| (f.cols(), f.rows()) == (cols, rows) && !f.has_kept());
        let reused = held.is_some();
        #[cfg(test)]
        {
            self.reused = reused;
        }
        let mut frame = held.unwrap_or_else(|| blank(cols, rows));
        self.marks.mark(Mark::Ahead(Part::Encode));
        self.draw(input, snow_ms, &mut frame, reused);
        frame
    }

    /// Leaves `marks` at the parts of every frame from the next on; the cells stay the same.
    pub fn set_marks(&mut self, marks: Marks) {
        self.marks = marks;
    }

    /// The spot of each placed ship in the last frame as (id, x, y) in picture pixels; ships
    /// sailing off, and ships less than half in the picture, are not in it. A ship under way is
    /// where it was drawn, not where it is going. The walk keys move over these.
    #[must_use]
    pub fn positions(&self) -> &[(String, i32, i32)] {
        &self.positions
    }

    /// The selected ship of the last frame when it was not in the picture, with the slot it
    /// holds or else the last of its zone; `None` when it was in the picture or none was
    /// selected.
    #[must_use]
    pub fn unberthed(&self) -> Option<&(String, i32, i32)> {
        self.unberthed.as_ref()
    }

    /// The lamp's x and the row beside the tower in the last frame, in picture pixels; `None`
    /// when that frame had no picture. A walk key from a selected lighthouse starts here.
    #[must_use]
    pub fn lighthouse(&self) -> Option<(i32, i32)> {
        self.lamp
    }

    /// Marks the lighthouse as selected, or not, from the next frame on: brackets round it and
    /// its own panel. The caller leaves `ComposeInput::selected` empty while it is.
    pub fn select_lighthouse(&mut self, selected: bool) {
        self.light_selected = selected;
    }

    /// The brackets of the selection marker in the last frame, if one was drawn.
    #[must_use]
    pub fn marker(&self) -> Option<Marker> {
        self.marker
    }

    /// Draws the next frame as [`Harbour::settle`] says: for a picture nobody could see.
    pub fn settle(&mut self) {
        self.harbour.settle();
        self.afloat.men.settle();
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

    /// Whether the last compose drew into the frame it was handed, for tests that have to
    /// know they reached that path.
    #[cfg(test)]
    pub(crate) fn reused(&self) -> bool {
        self.reused
    }

    /// Whether the last compose left the text grid as it was, because its plan was the one
    /// before's.
    #[cfg(test)]
    pub(crate) fn text_kept(&self) -> bool {
        self.text_kept.hit()
    }

    /// Ships the last frame drew sailing, for tests of what the app asks of the picture.
    #[cfg(test)]
    pub(crate) fn underway(&self) -> usize {
        self.harbour.motion.underway()
    }

    /// The share of sea ice the last frame drew, for tests of what the app feeds in.
    #[cfg(test)]
    pub(crate) fn ice_shown(&self) -> u16 {
        self.scene.as_ref().map_or(0, |(_, s)| s.ice_shown())
    }

    /// Paints the picture and the text over it into `frame`, which the picture fills; with
    /// `reused` it holds the last frame.
    fn draw(&mut self, input: &ComposeInput, snow_ms: u64, frame: &mut Frame, reused: bool) {
        let (view, selected, size) = (input.view, input.selected, (frame.cols(), frame.rows()));
        let scene = scene_for(&mut self.scene, size);
        shown::dress(scene, (self.snow, &self.catch), self.afloat.on);
        // Before the ships move: a new size snaps them to their slots instead of sailing them.
        self.harbour.resize(scene.view());
        self.harbour.select(selected);
        let Drawn { mut placed, ghosts } = ship_draws(view, &mut self.harbour, input.t_ms);
        chill(&mut placed, view, input.now_ms);
        self.harbour.bands.note(&placed, view);
        self.afloat.stir(scene, (&placed, &self.harbour), input);
        let sprites = with_crews(&mut self.harbour.crews, &placed, ghosts, input.t_ms);
        let cell = scene.view().label_cell();
        let seen: Vec<bool> = placed
            .iter()
            .map(|p| in_picture(scene.view(), &p.draw))
            .collect();
        let id_of = |p: &Placed| view.ships[p.ship_idx].id.as_str();
        // A selection that is not in the picture stays selected: the panel names it, and it gets
        // no marker as it has no box. Moving the marks to another ship would make Enter act on
        // a ship the screen does not name.
        let lit = |i: usize| placed.iter().zip(&seen).any(|(p, s)| *s && p.ship_idx == i);
        // The scene wants an index into the ships it draws, not into `view.ships`.
        let spotlight = spotlight_target(view, selected, lit)
            .and_then(|i| placed.iter().position(|p| p.ship_idx == i));
        let share = self.creep.share(asked_share(input), input.t_ms);
        let painted = SceneInput {
            t_ms: input.t_ms,
            ships: &sprites,
            spotlight,
            alarm: view.plan_limit.is_some(),
            ice: share,
        };
        self.marks.mark(Mark::Ahead(Part::Fleet));
        scene.paint_sea_ahead(sea_lead_ms(scene.view()));
        let drawn = scene.paint_marked_at(&painted, snow_ms, &mut self.marks).1;
        // After the paint, so the shade follows the ice drawn in this frame, not the last one.
        let iced = scene.ice_shown() > 0;
        let defer_bars = scene.takes_blocks_back();
        #[cfg(test)]
        let defer_bars = defer_bars && !self.force_painted_bars;
        let (pic, lamp) = (*scene.view(), scene.lamp());
        let row = scene.view().to_screen(0, fx(ROWS_OF_SHIPS[1])).1;
        self.lamp = Some((lamp.0, row));
        self.snowing
            .begin(self.snow.is_fast(), scene.frame(), (snow_ms, size));
        self.afloat
            .take(scene.dories(), scene.rack(), scene.pieces());
        self.afloat.go_out(scene, input);
        let canvas = scene.frame_mut();
        let pulse = ring_age(self.pressed_ms, input.t_ms)
            .inspect(|&age| paint_pulse(canvas, &pic, lamp, age));
        let said = answer_rows(self.keeper_answer.as_deref(), size.0);
        let bars = Bars::for_answer(said.len(), size.1);
        let rows = bars.interior();
        let in_view = || placed.iter().zip(&drawn).zip(&seen).filter(|(_, s)| **s);
        let (labelled, anchors): (Vec<&Placed>, Vec<LabelAnchor>) = in_view()
            .map(|((p, d), _)| (p, anchor(p, d, &pic, cell, rows)))
            .unzip();
        self.positions = in_view()
            .map(|((p, d), _)| (id_of(p).to_owned(), d.spot.0, d.spot.1))
            .collect();
        let at = (&pic, &self.harbour.layout);
        self.unberthed = walk::unshown(view, selected, &placed, &self.positions, at);
        let lit = Marker::round(lighthouse_body(&pic, lamp), pic.k, rows);
        let on_light = (self.light_selected, &lit);
        let marker = if self.light_selected {
            Some(lit)
        } else {
            selected_body(&placed, &seen, &drawn, view, selected)
                .map(|body| Marker::round(body, pic.k, rows))
        };
        self.marker = marker;
        let mut plan = plan_text(
            input,
            selected,
            (&labelled, &anchors),
            on_light,
            marker,
            (&pic, cell, size),
            &said,
        );
        plan.word_keys(self.porthole_hint, self.enter == Enter::SaysWhere);
        let named = self.text_kept.bring(
            &mut self.text_grid,
            plan,
            self.snowing.text(),
            &mut self.text_spare,
        );
        let deferred = defer_bars && bars.can_defer((named, iced), marker);
        let shades = self.snowing.bar_shades(canvas, bars, size, deferred);
        let mut trace = Trace::new(self.snowing.keeping().then_some(&mut self.snowing));
        if !deferred {
            bars.paint(canvas, &mut trace);
        }
        let blink = marker.map(|m| (m, marker::phase(input.t_ms)));
        let written = (cell, (named, iced));
        finish_picture(canvas, &self.text_spare, written, blink, &mut trace);
        self.afloat.keep(&self.text_spare, rows, size.0);
        self.marks.mark(Mark::Ran(Part::Labels));
        let old_text = reused.then(|| Over::new(self.snowing.text(), self.text_kept.same()));
        self.encoder.encode_sampled(canvas, frame, old_text, shades);
        self.marks.mark(Mark::Ran(Part::Encode));
        self.encoder
            .overlay_held(frame, canvas, &self.text_spare, shades);
        self.snowing.finish(&mut self.text_spare, pulse.is_some());
        self.marks.mark(Mark::Ran(Part::Overlay));
    }
}

#[cfg(test)]
mod snow_tests;
#[cfg(test)]
mod tests;
