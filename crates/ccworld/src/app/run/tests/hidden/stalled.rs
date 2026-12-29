//! Tests that nothing is drawn while the terminal is not reading, that the rest of a tick goes
//! on, and that a key pressed meanwhile is drawn once it reads again.

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

use super::*;
use crate::profile::Counters;
use crate::world::snowfall::Snow;

mod porthole;

const ID: &str = "stld4q7x-0000-4000-8000-000000000001";

/// A [`Term`] that is not reading during `unread` and has a write under way during `writing`,
/// both in milliseconds from the start, and whose keys arrive at set times.
struct Stall {
    term: Term,
    unread: Range<u64>,
    writing: Range<u64>,
    keys: VecDeque<(u64, Input)>,
}

impl Stall {
    fn new(r: &Rig) -> Stall {
        Stall {
            term: r.term(),
            unread: 0..0,
            writing: 0..0,
            keys: VecDeque::new(),
        }
    }

    fn at(&self) -> u64 {
        self.term.now.get() - START
    }

    fn shown_at(&self) -> Vec<u64> {
        self.term.presented_at.iter().map(|t| t - START).collect()
    }
}

impl Terminal for Stall {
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
        let next = self.keys.front().map(|(at, _)| START + at);
        if let Some(at) = next.filter(|at| *at <= end) {
            self.term.now.set(at.max(now));
            return self.keys.pop_front().into_iter().map(|(_, k)| k).collect();
        }
        self.term.now.set(end);
        Vec::new()
    }
    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        // As the adapter does: a frame it has no room for is left out.
        if self.ready() {
            self.term.present(frame)
        } else {
            Ok(())
        }
    }
    fn notify(&mut self, n: &Notification) -> io::Result<()> {
        if !self.keeping_up() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.term.notify(n)
    }
    fn keeping_up(&mut self) -> bool {
        !self.unread.contains(&self.at())
    }
    fn ready(&mut self) -> bool {
        self.keeping_up() && !self.writing.contains(&self.at())
    }
    fn focus_session(&mut self, pid: u32) {
        self.term.focus_session(pid);
    }
    fn request_focused(&mut self, pids: &[u32]) {
        self.term.request_focused(pids);
    }
    fn remote_status(&self) -> Option<String> {
        self.term.remote_status()
    }
    fn signalled(&self) -> Option<i32> {
        self.term.signalled()
    }
    fn reaches_screens(&self) -> bool {
        self.term.fake.reaches_screens()
    }
    fn request_screen(&mut self, pid: u32) {
        self.term.fake.request_screen(pid);
    }
    fn send_typed(&mut self, pid: u32, window: u64, what: ccworld_term::Typed) {
        self.term.fake.send_typed(pid, window, what);
    }
    fn set_typing(&mut self, typing: bool) {
        self.term.fake.set_typing(typing);
    }
    fn close_screen(&mut self) {
        self.term.fake.close_screen();
    }
}

/// Moves the clock to `at` and ticks.
fn tick(app: &mut App, src: &mut Sources, term: &mut Stall, at: u64) {
    term.term.now.set(START + at);
    app.tick(src, term, START + at).unwrap();
}

/// A rig with one session, ticked once while the terminal reads.
fn sailing(name: &str) -> (Rig, App, Sources, Stall, Arc<Counters>) {
    let r = rig(name);
    r.hooks();
    r.session(63, ID);
    let counters = Arc::new(Counters::new());
    let mut app = r.app().with_profile(Arc::clone(&counters));
    let (mut src, mut term) = (r.sources(), Stall::new(&r));
    tick(&mut app, &mut src, &mut term, 0);
    assert_eq!(app.composer.underway(), 1, "the ship is sailing in");
    (r, app, src, term, counters)
}

#[test]
fn a_terminal_that_does_not_read_is_drawn_nothing_and_the_rest_goes_on() {
    let (r, mut app, mut src, mut term, counters) = sailing("run-stall");
    term.unread = 100..3_000;
    r.ev(ID, START + 300, "PermissionRequest");
    counters.take();
    for k in 1..15 {
        tick(&mut app, &mut src, &mut term, k * 200);
    }
    app.redraw(&mut term).unwrap();
    assert_eq!(term.shown_at(), [0]);
    let got = counters.take();
    assert_eq!((got.frames, got.hidden_ticks), (0, 14));
    assert_eq!((got.context.ships, got.context.waiting), (1, 1));
    let asked = activity(&app, ID, START + 2_800);
    assert!(
        matches!(asked, Activity::Blocked { since_ms, .. } if since_ms == START + 300),
        "{asked:?}"
    );
    assert_eq!(app.composer.underway(), 1, "nothing was composed");

    tick(&mut app, &mut src, &mut term, 3_000);
    assert_eq!(term.shown_at(), [0, 3_000]);
    assert_eq!(app.composer.underway(), 0, "placed, not sailing");
    assert_eq!(counters.take().frames, 1);
    // A notice kept back is held for a focus answer again before it goes.
    tick(&mut app, &mut src, &mut term, 3_600);
    assert_eq!(term.term.fake.notes.len(), 1, "sent once it reads");
}

#[test]
fn a_hitch_of_under_a_second_leaves_the_ships_sailing() {
    let (_r, mut app, mut src, mut term, _counters) = sailing("run-hitch");
    term.unread = 100..700;
    for k in 1..5 {
        tick(&mut app, &mut src, &mut term, k * 200);
    }
    assert_eq!(term.shown_at(), [0, 800]);
    assert_eq!(app.composer.underway(), 1);
}

#[test]
fn a_snow_frame_is_not_composed_for_a_terminal_that_does_not_read() {
    let (_r, mut app, mut src, mut term, _counters) = sailing("run-stall-snow");
    app.composer.set_snow(Snow::Heavy);
    tick(&mut app, &mut src, &mut term, 200);
    let (touched, moment) = (term.term.fake.touched.len(), app.snow_ms);
    term.unread = 250..1_000;
    term.term.now.set(START + 300);
    app.snow_frame(&mut term, START + 300).unwrap();
    assert_eq!(term.shown_at(), [0, 200]);
    assert_eq!(term.term.fake.touched.len(), touched);
    assert_eq!(app.snow_ms, moment, "the snow was not moved");
}

/// The frames of `ticks` ticks of the loop with a key at `key`.
fn played(name: &str, key: u64, ticks: u64, shape: impl FnOnce(&mut Stall)) -> Vec<u64> {
    let r = rig(name);
    r.session(64, ID);
    let (mut app, mut src) = (r.app(), r.sources());
    let mut term = Stall::new(&r);
    term.keys = [(key, Input::Key(Key::Char('L')))].into();
    shape(&mut term);
    let now = Rc::clone(&r.now);
    run(
        &mut app,
        &mut src,
        &mut term,
        &move || now.get(),
        Some(ticks),
    )
    .unwrap();
    term.shown_at()
}

#[test]
fn a_key_pressed_during_a_stall_is_drawn_as_soon_as_the_terminal_reads() {
    let at = played("run-stall-key", 100, 5, |t| t.unread = 30..720);
    assert_eq!(at, [0, 750, 800]);
}

#[test]
fn a_key_that_finds_a_write_under_way_is_drawn_when_it_has_ended() {
    let at = played("run-busy-key", 10, 2, |t| t.writing = 5..22);
    assert_eq!(at, [0, 25, 200]);
}

#[test]
fn a_tick_that_finds_a_write_under_way_does_not_lose_the_key_owed() {
    let at = played("run-busy-tick", 195, 3, |t| t.writing = 190..203);
    assert_eq!(at, [0, 205, 400]);
}
