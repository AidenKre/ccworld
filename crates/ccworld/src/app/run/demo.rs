//! `ccworld demo`: a made-up harbour drawn as a real one is, for somebody who has set nothing
//! up. It has its own loop, because the app's is fed by files (docs/decisions/0230).
//!
//! Must not know: paths, the environment, Claude's files, notifications or window switching.

mod fleet;
#[cfg(test)]
mod tests;

use std::io;
use std::time::Duration;

use ccworld_term::{Frame, Input, Key, Terminal};

use super::TICK_MS;
use super::redraw::{KeyFrames, key_frame_ms};
use super::snowing::SnowFrames;
use crate::app::sight::Sight;
use crate::app::state::{FLASH_MS, NOBODY_WAITS, dir_of};
use crate::prefs::Prefs;
use crate::ui::compose::{ComposeInput, Composer, Fit, fit};
use crate::ui::legend;
use crate::ui::select::Selection;
use crate::ui::text::LocalTime;

pub use fleet::{LOOP_MS, fleet};

/// The line that stays on screen under the top bar.
pub const BANNER: &str = "DEMO: made-up ships. None of your files are read. To see your own, quit and run: ccworld setup";
/// What Enter says.
pub const NO_WINDOW: &str = "a demo ship has no window to go to";
/// What the keys say that open a screen about real sessions.
pub const NOT_HERE: &str = "not part of the demo";

/// The demo between two inputs: what is selected, what is said and the last picture.
#[derive(Default)]
struct Demo {
    composer: Composer,
    selection: Selection,
    sight: Sight,
    prefs: Prefs,
    flash: Option<(&'static str, u64)>,
    /// Seconds the local time is east of UTC.
    offset_s: i32,
    quit: bool,
    /// The legend is open over the picture, and keys go to it.
    legend: bool,
    /// The wall clock of the last tick; none before the first.
    at_ms: Option<u64>,
    /// How far the story and the animation have run.
    anim_ms: u64,
    /// The animation time of the snow last shown.
    snow_ms: u64,
    /// The last frame, kept only while a snow frame may patch it.
    held: Option<Frame>,
}

impl Demo {
    fn new(offset_s: i32) -> Demo {
        let mut demo = Demo {
            composer: Composer::new(),
            offset_s,
            ..Demo::default()
        };
        demo.composer.set_snow(demo.prefs.snow);
        demo
    }

    /// Applies one input. In a window too small for the picture only quitting is left.
    fn handle(&mut self, input: &Input, size: (u16, u16), now_ms: u64) {
        let Input::Key(key) = *input else {
            return;
        };
        // A window too small for the picture shows no legend, so there `q` quits.
        let room = fit(size.0, size.1) != Fit::TooSmall;
        if self.legend && room && key != Key::CtrlC {
            self.legend = !legend::closes(key);
            return;
        }
        if matches!(key, Key::Char('q') | Key::Esc | Key::CtrlC) {
            self.quit = true;
            return;
        }
        if !room {
            return;
        }
        if let Some(dir) = dir_of(key) {
            let ships = self.composer.positions();
            let (ghost, lamp) = (self.composer.unberthed(), self.composer.lighthouse());
            self.selection.step_dir(dir, ships, ghost, lamp);
            return;
        }
        match key {
            Key::Tab | Key::BackTab => {
                let view = fleet(self.anim_ms, now_ms);
                self.selection.step_queue(key == Key::Tab, &view);
            }
            Key::Char('n') => {
                if !self.selection.step_waiting(&fleet(self.anim_ms, now_ms)) {
                    self.flash = Some((NOBODY_WAITS, now_ms));
                }
            }
            Key::Char('L') => self.selection.toggle_lighthouse(),
            Key::Char('?') => self.legend = true,
            Key::Enter => self.flash = Some((NO_WINDOW, now_ms)),
            Key::Char('p' | 'r' | 's' | 'u' | 'w') => self.flash = Some((NOT_HERE, now_ms)),
            _ => {}
        }
    }

    /// Moves the story on to `now_ms` and draws it. A wall clock that stepped back does not
    /// turn the story back.
    fn tick(&mut self, term: &mut dyn Terminal, now_ms: u64) -> io::Result<()> {
        self.anim_ms += self.at_ms.map_or(0, |at| now_ms.saturating_sub(at));
        self.at_ms = Some(now_ms);
        self.draw(term)
    }

    /// Whether the terminal is reading; after a long stall the ships are placed, not sailed
    /// (docs/decisions/0190).
    fn reads(&mut self, term: &mut dyn Terminal, now_ms: u64) -> bool {
        let reading = term.keeping_up();
        if self.sight.read(reading, now_ms) {
            self.composer.settle();
        }
        reading
    }

    /// Draws the moment of the last tick.
    fn draw(&mut self, term: &mut dyn Terminal) -> io::Result<()> {
        let Some(now_ms) = self.at_ms else {
            return Ok(());
        };
        if !self.reads(term, now_ms) {
            return Ok(());
        }
        let view = fleet(self.anim_ms, now_ms);
        self.selection.ensure(&view);
        let said = self
            .flash
            .filter(|(_, at)| now_ms.saturating_sub(*at) < FLASH_MS)
            .map(|(text, _)| text.to_string());
        self.composer.say_keeper(Some(BANNER.to_string()));
        let pictures = term.cell_pixels().is_some();
        self.composer.set_pictures(pictures);
        self.composer
            .select_lighthouse(self.selection.on_lighthouse());
        let offset_s = self.offset_s;
        let offset_at = move |_: u64| offset_s;
        let input = ComposeInput {
            view: &view,
            selected: self.selection.get(),
            rename: None,
            notices: said.as_slice(),
            now_ms,
            local: LocalTime::new(&offset_at, offset_s, self.prefs.hours),
            t_ms: self.anim_ms,
            sea_ice: self.prefs.sea_ice,
            ice_start: self.prefs.ice_start,
        };
        let (cols, rows) = term.size();
        self.snow_ms = self.snow_ms.max(self.anim_ms);
        let held = self.held.take();
        let mut frame = self
            .composer
            .compose_snowed_into(&input, self.snow_ms, cols, rows, held);
        let boxed = self.legend && fit(cols, rows) != Fit::TooSmall;
        if boxed {
            let open = legend::Open { porthole: false };
            if let Some(area) = legend::draw(&mut frame, open) {
                self.composer.cover(area);
            }
        }
        term.set_sprites(if pictures {
            self.composer.sprites()
        } else {
            Vec::new()
        });
        let shown = term.present(&frame);
        // A snow frame patches the picture alone, so none follows a frame with a box.
        let patched = self.composer.snow().is_fast() && fit(cols, rows) == Fit::Fits && !boxed;
        self.held = patched.then_some(frame);
        shown
    }

    /// Moves only the snow of the last frame, between two ticks (docs/decisions/0123).
    fn snow_frame(&mut self, term: &mut dyn Terminal, now_ms: u64) -> io::Result<()> {
        let Some(at_ms) = self.at_ms else {
            return Ok(());
        };
        if !self.reads(term, at_ms) {
            return Ok(());
        }
        let size = term.size();
        let held = self.held.take();
        let Some(mut frame) = held.filter(|f| (f.cols(), f.rows()) == size) else {
            return Ok(());
        };
        let t_ms = (self.anim_ms + now_ms.saturating_sub(at_ms)).max(self.snow_ms);
        // Where the composer cannot patch the frame, the next tick draws a whole one.
        let Some(cells) = self.composer.snow_frame(t_ms, &mut frame) else {
            return Ok(());
        };
        self.snow_ms = t_ms;
        let shown = term.present_touched(&frame, &cells);
        self.held = Some(frame);
        shown
    }
}

/// When the tick after the one that fell due at `due_ms` and ran at `now_ms` falls due. One more
/// than a tick behind starts the count again, rather than making up what was missed.
fn next_due(due_ms: u64, now_ms: u64) -> u64 {
    if now_ms - due_ms > TICK_MS {
        now_ms + TICK_MS
    } else {
        due_ms + TICK_MS
    }
}

/// Plays the demo on `term` until the person quits, a signal arrives, `max_ticks` ticks have
/// run or a frame cannot be presented. Ticks, frames for keys and snow frames fall due as in
/// [`super::run`]; `clock` gives milliseconds since the epoch, and `offset_s` how far east of
/// UTC the times on screen are.
pub fn run(
    term: &mut dyn Terminal,
    clock: &dyn Fn() -> u64,
    offset_s: i32,
    max_ticks: Option<u64>,
) -> io::Result<()> {
    let mut demo = Demo::new(offset_s);
    let mut next = clock();
    let mut ticks = 0;
    let mut keys = KeyFrames::default();
    let mut snow = SnowFrames::default();
    loop {
        let now = clock();
        // The wall clock can step back, and no wait may be longer than a tick.
        next = next.min(now + TICK_MS);
        let gap = key_frame_ms(term.size());
        let retry = keys.retry_ms(term);
        let wait = snow.cut(keys.cut(next.saturating_sub(now), now, gap, retry), now);
        for input in term.poll_input(Duration::from_millis(wait)) {
            keys.note(&input);
            demo.handle(&input, term.size(), clock());
        }
        if demo.quit || term.signalled().is_some() {
            return Ok(());
        }
        let now = clock();
        if now >= next {
            let ready = term.ready();
            demo.tick(term, now)?;
            if ready {
                keys.shown();
            }
            snow.after_tick(clock(), demo.held.is_some());
            next = next_due(next, now);
            ticks += 1;
            if max_ticks.is_some_and(|m| ticks >= m) {
                return Ok(());
            }
        } else if term.ready() && keys.due(now, gap) {
            demo.draw(term)?;
        } else if snow.due(now) {
            demo.snow_frame(term, now)?;
        }
    }
}
