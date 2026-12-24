//! Tests that a key is not lost to a frame the terminal has no room for.

use std::collections::VecDeque;
use std::ops::Range;

use super::*;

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
}

/// The frames of `ticks` ticks of the loop with a key at `key`.
fn played(name: &str, key: u64, ticks: u64, shape: impl FnOnce(&mut Stall)) -> Vec<u64> {
    let r = rig(name);
    r.session(64, "stld4q7x-0000-4000-8000-000000000001");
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
fn a_key_that_finds_a_write_under_way_is_drawn_when_it_has_ended() {
    let at = played("run-busy-key", 10, 2, |t| t.writing = 5..22);
    assert_eq!(at, [0, 25, 200]);
}

#[test]
fn a_tick_that_finds_a_write_under_way_does_not_lose_the_key_owed() {
    let at = played("run-busy-tick", 195, 3, |t| t.writing = 190..203);
    assert_eq!(at, [0, 205, 400]);
}
