//! Tests for the frame a key draws ahead of its tick: when it is drawn, how often, and that it
//! moves nothing the key did not.

mod porthole;
mod sprites;

use std::collections::VecDeque;
use std::sync::Arc;

use super::*;
use crate::app::run::redraw::{KEY_FRAME_MIN_MS as KEY_FRAME_MS, key_frame_ms};
use crate::profile::Counters;
use ccworld_term::Typed;

/// A [`Term`] whose keys arrive at set times: a poll returns at the next one if it falls within
/// the wait, and otherwise takes the whole wait.
struct Timed {
    term: Term,
    keys: VecDeque<(u64, Input)>,
}

impl Timed {
    fn new(r: &Rig, keys: &[(u64, Input)]) -> Timed {
        let keys = keys.iter().map(|(at, k)| (START + at, k.clone())).collect();
        Timed {
            term: r.term(),
            keys,
        }
    }

    /// When each frame was presented, from the start.
    fn shown_at(&self) -> Vec<u64> {
        self.term.presented_at.iter().map(|t| t - START).collect()
    }

    fn frame_at(&self, at: u64) -> &Frame {
        let i = self.shown_at().iter().position(|&t| t == at).unwrap();
        &self.term.fake.frames[i]
    }
}

impl Terminal for Timed {
    fn size(&self) -> (u16, u16) {
        self.term.size()
    }
    fn caps(&self) -> Caps {
        self.term.caps()
    }
    fn poll_input(&mut self, timeout: Duration) -> Vec<Input> {
        let ms = u64::try_from(timeout.as_millis()).unwrap();
        assert!(self.term.waits.len() < 10_000, "the loop spins");
        self.term.waits.push(ms);
        let (now, end) = (self.term.now.get(), self.term.now.get() + ms);
        let mut got = Vec::new();
        if let Some(&(at, _)) = self.keys.front().filter(|(at, _)| *at <= end) {
            let at = at.max(now);
            self.term.now.set(at);
            while self.keys.front().is_some_and(|(t, _)| *t <= at) {
                got.extend(self.keys.pop_front().map(|(_, k)| k));
            }
        } else {
            self.term.now.set(end);
        }
        got
    }
    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        self.term.present(frame)
    }
    fn notify(&mut self, n: &Notification) -> io::Result<()> {
        self.term.notify(n)
    }
    fn focus_session(&mut self, pid: u32) {
        self.term.focus_session(pid);
    }
    fn request_focused(&mut self, pids: &[u32]) {
        self.term.request_focused(pids);
    }
    fn request_visibility(&mut self) {
        self.term.request_visibility();
    }
    fn reaches_screens(&self) -> bool {
        self.term.fake.reaches_screens()
    }
    fn request_screen(&mut self, pid: u32) {
        self.term.fake.request_screen(pid);
    }
    fn send_typed(&mut self, pid: u32, window: u64, what: Typed) {
        self.term.fake.send_typed(pid, window, what);
    }
    fn set_typing(&mut self, typing: bool) {
        self.term.fake.set_typing(typing);
    }
    fn close_screen(&mut self) {
        self.term.fake.close_screen();
    }
    fn last_present(&self) -> ccworld_term::PresentStats {
        self.term.last_present()
    }
    fn remote_status(&self) -> Option<String> {
        self.term.remote_status()
    }
    fn signalled(&self) -> Option<i32> {
        self.term.signalled()
    }
}

/// Runs `ticks` ticks over a working and a blocked session with `keys` arriving as timed.
fn played(name: &str, keys: &[(u64, Input)], ticks: u64) -> Timed {
    let r = rig(name);
    r.session(11, "a");
    r.session(12, "b");
    r.ev("b", START - 5_000, "PermissionRequest");
    let (mut app, mut src) = (r.app(), r.sources());
    let mut term = Timed::new(&r, keys);
    let now = Rc::clone(&r.now);
    run(
        &mut app,
        &mut src,
        &mut term,
        &move || now.get(),
        Some(ticks),
    )
    .unwrap();
    term
}

fn key(key: Key) -> Input {
    Input::Key(key)
}

#[test]
fn a_cursor_key_is_on_screen_the_moment_it_arrives() {
    // `L` moves the cursor to the lighthouse, wherever the ships are.
    let term = played("redraw-once", &[(70, key(Key::Char('L')))], 3);
    assert_eq!(term.shown_at(), [0, 70, 200, 400]);
    let (before, early) = (term.frame_at(0), term.frame_at(70));
    assert_ne!(early, before, "the cursor moved");
}

#[test]
fn text_pasted_into_the_rename_editor_is_on_screen_at_once() {
    let keys = [
        (30, key(Key::Char('r'))),
        (130, Input::Paste("zz".to_owned())),
    ];
    let term = played("redraw-paste", &keys, 2);
    assert_eq!(term.shown_at(), [0, 30, 130, 200]);
    assert_ne!(term.frame_at(130), term.frame_at(30));
}

#[test]
fn the_early_frame_moves_nothing_and_leaves_every_tick_as_it_was() {
    // `x` does nothing, so any cell that differs was moved by the extra frames themselves.
    let keys: Vec<(u64, Input)> = (0..40)
        .map(|k| (110 + k * 90, key(Key::Char('x'))))
        .collect();
    let pressed = played("redraw-still", &keys, 21);
    let quiet = played("redraw-quiet", &[], 21);
    assert!(pressed.shown_at().len() > quiet.shown_at().len() + 30);
    let mut last = 0;
    for at in pressed.shown_at() {
        if at % TICK_MS == 0 {
            assert_eq!(pressed.frame_at(at), quiet.frame_at(at), "tick at {at}");
            last = at;
        } else {
            assert_eq!(pressed.frame_at(at), quiet.frame_at(last), "early at {at}");
        }
    }
    assert_eq!(last, 20 * TICK_MS);
}

#[test]
fn a_held_key_draws_no_closer_than_the_cap_and_no_press_waits_longer_than_it() {
    // The fastest repeat macOS offers in its settings.
    let presses: Vec<u64> = (0..33).map(|k| 215 + k * 30).collect();
    let keys: Vec<(u64, Input)> = presses.iter().map(|&at| (at, key(Key::Right))).collect();
    let term = played("redraw-held", &keys, 11);
    let shown = term.shown_at();
    let early: Vec<u64> = shown.iter().copied().filter(|t| t % TICK_MS != 0).collect();
    for pair in early.windows(2) {
        assert!(pair[1] - pair[0] >= KEY_FRAME_MS, "{early:?}");
    }
    assert!(early.len() >= 15, "{early:?}");
    for &press in &presses {
        let next = shown.iter().find(|&&t| t >= press).unwrap();
        assert!(next - press <= KEY_FRAME_MS, "{press} shown at {next}");
    }
    let ticks: Vec<u64> = shown.iter().copied().filter(|t| t % TICK_MS == 0).collect();
    assert_eq!(ticks, (0..11).map(|k| k * TICK_MS).collect::<Vec<_>>());
}

#[test]
fn a_press_inside_the_cap_is_drawn_when_the_cap_ends_and_then_the_loop_rests() {
    let keys = [(50, key(Key::Right)), (60, key(Key::Right))];
    let term = played("redraw-trail", &keys, 3);
    assert_eq!(term.shown_at(), [0, 50, 50 + KEY_FRAME_MS, 200, 400]);
    let rest = 150 - KEY_FRAME_MS;
    assert_eq!(term.term.waits, [0, 200, 150, KEY_FRAME_MS - 10, rest, 200]);
}

#[test]
fn with_no_key_the_loop_wakes_for_ticks_alone() {
    let term = played("redraw-idle", &[], 4);
    assert_eq!(term.term.waits, [0, 200, 200, 200]);
    assert_eq!(term.shown_at(), [0, 200, 400, 600]);
}

#[test]
fn a_key_while_the_picture_is_out_of_sight_draws_nothing() {
    let keys = [
        (20, Input::FocusLost),
        (30, Input::Visibility { hidden: true }),
        (250, key(Key::Right)),
    ];
    let term = played("redraw-hidden", &keys, 3);
    assert_eq!(term.shown_at(), [0]);
}

#[test]
fn the_profiler_counts_an_early_frame_and_what_it_wrote() {
    let r = rig("redraw-profile");
    r.session(11, "a");
    let counters = Arc::new(Counters::new());
    let mut app = r.app().with_profile(Arc::clone(&counters));
    let mut src = r.sources();
    let mut term = Timed::new(&r, &[(70, key(Key::Right))]);
    let now = Rc::clone(&r.now);
    run(&mut app, &mut src, &mut term, &move || now.get(), Some(2)).unwrap();
    let got = counters.take();
    assert_eq!((got.frames, got.bytes, got.cells), (3, 3 * 700, 3 * 9));
}

#[test]
fn the_cap_is_50_ms_for_small_windows_and_grows_with_the_cells() {
    let sizes = [
        (136, 40),
        (200, 40),
        (272, 80),
        (408, 120),
        (680, 200),
        (4000, 1000),
    ];
    let got: Vec<u64> = sizes.map(key_frame_ms).to_vec();
    assert_eq!(got, [50, 50, 64, 146, 200, 200]);
}

#[test]
fn in_a_big_window_a_held_key_is_drawn_no_closer_than_that_window_s_cap() {
    let gap = key_frame_ms((408, 120));
    let r = rig("redraw-big");
    r.session(11, "a");
    let (mut app, mut src) = (r.app(), r.sources());
    let keys: Vec<(u64, Input)> = (0..20).map(|k| (215 + k * 30, key(Key::Right))).collect();
    let mut term = Timed::new(&r, &keys);
    term.term.fake.size = (408, 120);
    let now = Rc::clone(&r.now);
    run(&mut app, &mut src, &mut term, &move || now.get(), Some(4)).unwrap();
    let early: Vec<u64> = term
        .shown_at()
        .into_iter()
        .filter(|t| t % TICK_MS != 0)
        .collect();
    assert!(early.len() >= 3, "{early:?}");
    for pair in early.windows(2) {
        assert!(pair[1] - pair[0] >= gap, "{early:?}");
    }
}
