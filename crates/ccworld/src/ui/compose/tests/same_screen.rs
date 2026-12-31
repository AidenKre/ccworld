//! The same-screen harness (docs/decisions/0152): a composer and the real terminal adapter are
//! driven as the app drives them, and after every frame that arrives the screen must look as a
//! compose from scratch does, whatever the composer, the scene, the encoder and the adapter
//! keep from earlier frames to save work.
//!
//! The limit: a cache in the harbour or in a static is shared with the compose from scratch,
//! and so not judged, until a hook turns it off there, as `Harbour::cool` and `unremembered`
//! do.
//!
//! Must not know: how any of them saves that work.

mod seen;
mod stories;

use ccworld_term::diff::diff;
use ccworld_term::testutil::{Screen, StandIn};
use ccworld_term::{Cell, Frame, Style};

use super::*;
use crate::world::dory::unremembered;
use seen::Eye;

/// A window below the size from which a scene takes back only the blocks it wrote.
const SMALL: (u16, u16) = (136, 40);
/// A window of 30,000 cells, the smallest that does.
const LARGE: (u16, u16) = (300, 100);

/// Forgets all that `composer` keeps only to save work, before it composes a window of `size`.
/// A field of its own not named here starts anew, and new history fails a story that reaches it
/// until it is named (docs/decisions/0152).
fn forget(composer: &mut Composer, size: (u16, u16)) {
    let mut was = std::mem::take(composer);
    was.harbour.cool();
    // A scene of another size goes here too, so that keeping one by mistake is seen. A window
    // too small for the picture leaves the scene as it is.
    let small = fit(size.0, size.1) == Fit::TooSmall;
    let scene = was.scene.filter(|(held, _)| small || *held == size);
    *composer = Composer {
        scene: scene.map(|(held, scene)| (held, scene.cold())),
        harbour: was.harbour,
        creep: was.creep,
        snow: was.snow,
        light_selected: was.light_selected,
        pressed_ms: was.pressed_ms,
        keeper_answer: was.keeper_answer,
        force_painted_bars: true,
        ..Composer::default()
    };
    composer.afloat.on = was.afloat.on;
    composer.afloat.men = was.afloat.men;
    composer.afloat.men.cool();
}

/// What a tick's frame was composed from, for the reference of the snow frame after it.
struct Moment {
    view: FleetView,
    selected: Option<String>,
    t_ms: u64,
    size: (u16, u16),
}

impl Moment {
    fn compose(&self, composer: &mut Composer, snow_ms: u64) -> Frame {
        forget(composer, self.size);
        let input = ComposeInput {
            t_ms: self.t_ms,
            now_ms: NOW_MS + self.t_ms,
            ..input(&self.view, self.selected.as_deref())
        };
        let frame =
            unremembered(|| composer.compose_snowed(&input, snow_ms, self.size.0, self.size.1));
        assert!(
            !composer.reused(),
            "the reference is not composed from scratch"
        );
        frame
    }
}

/// How often each kind of frame reached the screen or failed to.
#[derive(Debug, Default)]
struct Tally {
    /// Frames presented whole.
    whole: usize,
    /// Snow frames presented as the cells they changed.
    patches: usize,
    /// Frames whose write failed.
    failed: usize,
    /// Frames composed by a scene that takes blocks back.
    blocks: usize,
    /// Frames composed into the frame shown last.
    held: usize,
    /// Pictures held against those of a compose from scratch.
    dories: usize,
}

/// The app's part: the fleet, the window and the frame kept for a snow frame.
struct Rig {
    /// The composer under test.
    composer: Composer,
    /// Its history, composed from scratch at every tick's moment.
    at_tick: Composer,
    /// Its history, composed from scratch at every snow frame's moment.
    at_snow: Composer,
    term: StandIn,
    eye: Eye,
    size: (u16, u16),
    view: FleetView,
    selected: Option<String>,
    /// A box lies over the picture.
    boxed: bool,
    t_ms: u64,
    /// The snow's moment in the last frame.
    snow_ms: u64,
    shown: Option<Frame>,
    /// The last whole compose, while `at_snow` has yet to follow it.
    pending: Option<Moment>,
    steps: usize,
    tally: Tally,
}

impl Rig {
    fn new(size: (u16, u16), view: FleetView) -> Rig {
        Rig {
            composer: Composer::new().creeping(),
            at_tick: Composer::new().creeping(),
            at_snow: Composer::new().creeping(),
            term: StandIn::new().unwrap(),
            eye: Eye::new(),
            size,
            view,
            selected: None,
            boxed: false,
            t_ms: T0,
            snow_ms: 0,
            shown: None,
            pending: None,
            steps: 0,
            tally: Tally::default(),
        }
    }

    /// Does `what` to the composer and to both references.
    fn all(&mut self, what: impl Fn(&mut Composer)) {
        what(&mut self.composer);
        what(&mut self.at_tick);
        what(&mut self.at_snow);
    }

    fn snow(&mut self, snow: Snow) {
        self.all(|c| c.set_snow(snow));
    }

    /// Has `at_snow` follow a whole compose that no snow frame came after.
    fn catch_up(&mut self) {
        if let Some(moment) = self.pending.take() {
            moment.compose(&mut self.at_snow, moment.t_ms);
        }
    }

    /// The next tick.
    fn tick(&mut self) {
        self.t_ms += 200;
        self.redraw();
    }

    /// The whole frame at the last tick's moment, as a key draws it.
    fn redraw(&mut self) {
        self.catch_up();
        let moment = Moment {
            view: self.view.clone(),
            selected: self.selected.clone(),
            t_ms: self.t_ms,
            size: self.size,
        };
        self.snow_ms = self.snow_ms.max(self.t_ms);
        let input = ComposeInput {
            t_ms: self.t_ms,
            now_ms: NOW_MS + self.t_ms,
            ..input(&moment.view, moment.selected.as_deref())
        };
        let (cols, rows) = self.size;
        let held = self.shown.take();
        let mut frame = self
            .composer
            .compose_snowed_into(&input, self.snow_ms, cols, rows, held);
        self.tally.held += usize::from(self.composer.reused());
        let mut want = moment.compose(&mut self.at_tick, self.snow_ms);
        // The dories are no cells of the screen: they are held against the reference here.
        let dories = self.composer.sprites();
        assert_eq!(dories, self.at_tick.sprites(), "t {}", self.t_ms);
        self.tally.dories += dories.len();
        self.pending = Some(moment);
        if self.boxed {
            draw_box(&mut frame);
            draw_box(&mut want);
        }
        if let Some((_, scene)) = &self.composer.scene {
            self.tally.blocks += usize::from(scene.takes_blocks_back());
        }
        self.present(&frame, None, &want);
        self.shown = (self.composer.snow().is_fast() && !self.boxed).then_some(frame);
    }

    /// The frame 100 ms after the tick: the cells the snow touched, or a whole frame where the
    /// composer cannot say which those are.
    fn snow_frame(&mut self) {
        if self.boxed {
            return;
        }
        let at = (self.t_ms + 100).max(self.snow_ms);
        let patch = match self.shown.take() {
            Some(mut frame) if (frame.cols(), frame.rows()) == self.size => self
                .composer
                .snow_frame(at, &mut frame)
                .map(|cells| (frame, cells)),
            _ => None,
        };
        self.snow_ms = at;
        let Some((frame, cells)) = patch else {
            self.redraw();
            return;
        };
        let moment = self.pending.take().expect("a second snow frame for a tick");
        let want = moment.compose(&mut self.at_snow, at);
        self.present(&frame, Some(&cells), &want);
        self.shown = Some(frame);
    }

    /// Shows `frame` and, unless the write fails, holds the screen against `want`.
    fn present(&mut self, frame: &Frame, cells: Option<&[(u16, u16)]>, want: &Frame) {
        self.steps += 1;
        if self.term.show(frame, cells).is_err() {
            self.tally.failed += 1;
            return;
        }
        match cells {
            Some(cells) => self.tally.patches += usize::from(!cells.is_empty()),
            None => self.tally.whole += 1,
        }
        let mut screen = Screen::new(want.cols(), want.rows());
        let mut bytes = Vec::new();
        diff(None, want, self.term.caps(), &mut bytes);
        screen.play(&bytes);
        let step = format!(
            "frame {} ({}, {:?}, {:?} snow, t {})",
            self.steps,
            if cells.is_some() { "patch" } else { "whole" },
            self.size,
            self.composer.snow(),
            self.t_ms,
        );
        self.eye
            .assert_same(self.term.screen(), &screen, want.cols(), &step);
    }

    /// `ticks` ticks, each with the snow frame after it.
    fn run(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.tick();
            self.snow_frame();
        }
    }

    /// `ticks` ticks pass with the picture out of sight, then it is shown again.
    fn hidden_for(&mut self, ticks: u64, meanwhile: impl FnOnce(&mut Rig)) {
        self.catch_up();
        self.t_ms += 200 * ticks;
        meanwhile(self);
        self.all(Composer::settle);
        self.run(1);
    }
}

/// A box over the picture, as the settings screen lies over it.
fn draw_box(frame: &mut Frame) {
    let style = Style {
        fg: tone_rgb(Tone::Bright),
        bg: SHADE,
        bold: true,
    };
    for row in 8..20.min(frame.rows()) {
        for col in 20..70.min(frame.cols()) {
            frame.set(col, row, Cell::Glyph { ch: '#', style });
        }
    }
}
