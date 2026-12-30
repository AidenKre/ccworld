//! The porthole's thread: the window it is bound to, and every check made before kitty is
//! asked to show it, type into it or scroll it.
//!
//! Must not know: the app's types.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use super::echo::Echo;
use super::scroll::{self, Pending, Scroll, TO_END};
use super::{
    MAX_PASTE, MOVED, NO_ANSWER, NO_WINDOW, PASTE_TOO_LONG, PortholeParts, REMOTE_IS_OFF, Request,
    Typed, WINDOW_GONE,
};
use crate::kitty::Incoming;
use crate::locate::{instance_socket, kitty_env};
use crate::ls::{OsWindow, Window};
use crate::pane::{ScreenText, parse_screen};
use crate::rc::Remote;
use crate::{Base, Input, Key, Mods};

/// The window the thread reads and types into.
pub(super) struct Bound {
    pub(super) pid: u32,
    /// Kitty's id for the window.
    pub(super) id: u64,
    pub(super) remote: Remote,
    /// Which binding this is, as given out in [`ScreenText::window`].
    pub(super) number: u64,
    /// Whether the window was on the alternate screen when last asked.
    pub(super) alternate: bool,
    /// The window's size as (columns, lines) when last asked, if kitty said.
    pub(super) cells: Option<(u16, u16)>,
    /// The rows of the screen last read.
    pub(super) rows: usize,
    /// Whether the program was scrolled from here and not yet put back.
    pub(super) scrolled: bool,
}

impl Bound {
    /// Asks kitty whether it still has this window with the pid in its foreground, and if so
    /// notes which screen the window is on. False if not.
    fn look(&mut self, deadline: Duration) -> bool {
        let windows = self.remote.ls_window(self.id, deadline);
        let found = windows.ok().and_then(|w| {
            window_of(&w, self.pid, Some(self.id)).map(|w| (on_alternate(w), w.cells))
        });
        (self.alternate, self.cells) = found.unwrap_or((false, None));
        found.is_some()
    }
}

/// Whether kitty says the window is on the alternate screen; unsaid is no.
fn on_alternate(window: &Window) -> bool {
    window.in_alternate_screen == Some(true)
}

/// The window, of `id` if given, that has `pid` in its foreground. A shell that has
/// taken the terminal back does not count, even in the window the session started in.
fn window_of(windows: &[OsWindow], pid: u32, id: Option<u64>) -> Option<&Window> {
    let all = windows
        .iter()
        .flat_map(|os| &os.tabs)
        .flat_map(|tab| &tab.windows);
    all.filter(|w| id.is_none_or(|id| w.id == id))
        .find(|w| w.foreground_pids.contains(&pid))
}

/// The thread's own state.
pub(super) struct State {
    pub(super) parts: PortholeParts,
    pub(super) bound: Option<Bound>,
    /// The number of the latest binding.
    pub(super) last: u64,
    /// The reads owed after a send.
    pub(super) echo: Echo,
    /// Requests taken off the channel and not yet done.
    pub(super) waiting: VecDeque<Request>,
    /// Scroll steps done but perhaps not yet drawn: when each was, and its ticket.
    pub(super) settling: VecDeque<(Instant, u64)>,
    /// The latest ticket whose step has had time to be drawn.
    pub(super) seen: u64,
}

impl State {
    pub(super) fn run(mut self, requests: &Receiver<Request>) {
        // Whether the last thing done was a read that went ahead of the queue.
        let mut ahead = false;
        loop {
            ahead = !ahead && self.read_goes_first(requests);
            let request = if ahead {
                Err(RecvTimeoutError::Timeout)
            } else {
                self.next_request(requests)
            };
            let answer = match request {
                Ok(Request::Read(pid)) => self.read(pid, true),
                Ok(Request::Send { pid, window, what }) => self
                    .send(pid, window, &what)
                    .err()
                    .map(|why| Input::SendFailed { pid, why }),
                Ok(Request::Scroll {
                    pid,
                    window,
                    step,
                    ticket,
                }) => {
                    let (steps, last) = self.merged(requests, (pid, window), (step, ticket));
                    // Timed from before the send, so that the read it brings on counts.
                    self.settling.push_back((Instant::now(), last));
                    let done = self.scroll(pid, window, steps);
                    done.err().map(|why| Input::SendFailed { pid, why })
                }
                Ok(Request::Close) => {
                    self.let_go();
                    self.echo.drop_all();
                    None
                }
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(pid) = self.bound.as_ref().map(|b| b.pid) {
                        self.read(pid, false)
                    } else {
                        self.echo.drop_all();
                        None
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            };
            if let Some(input) = answer
                && self.parts.reply.send(Incoming::Reply(input)).is_err()
            {
                break;
            }
        }
        self.let_go();
    }

    /// Whether a read is due and a send or a scroll is queued. The read then goes first: a
    /// queue that fills faster than it empties would otherwise leave the screen unread.
    fn read_goes_first(&mut self, requests: &Receiver<Request>) -> bool {
        self.waiting.extend(requests.try_iter());
        self.echo.due.is_some_and(|at| at <= Instant::now())
            && matches!(
                self.waiting.front(),
                Some(Request::Send { .. } | Request::Scroll { .. })
            )
    }

    /// The oldest queued request, waiting for one until a read is due.
    fn next_request(&mut self, requests: &Receiver<Request>) -> Result<Request, RecvTimeoutError> {
        match (self.waiting.pop_front(), self.echo.due) {
            (Some(request), _) => Ok(request),
            (None, None) => requests.recv().map_err(|_| RecvTimeoutError::Disconnected),
            (None, Some(at)) => requests.recv_timeout(at.saturating_duration_since(Instant::now())),
        }
    }

    /// `first` and every step for the same window that waits right behind it, as one, with
    /// the ticket of the last of them.
    pub(super) fn merged(
        &mut self,
        requests: &Receiver<Request>,
        to: (u32, u64),
        (first, mut last): (Scroll, u64),
    ) -> (Pending, u64) {
        let mut steps = Pending::of(first);
        self.waiting.extend(requests.try_iter());
        while let Some(&Request::Scroll {
            pid,
            window,
            step,
            ticket,
        }) = self.waiting.front()
            && (pid, window) == to
            && steps.take(step)
        {
            last = ticket;
            self.waiting.pop_front();
        }
        (steps, last)
    }

    /// The latest ticket whose step was done at least `settle` ago.
    pub(super) fn drawn(&mut self) -> u64 {
        while let Some(&(at, ticket)) = self.settling.front()
            && at.elapsed() >= self.parts.settle
        {
            self.seen = ticket;
            self.settling.pop_front();
        }
        self.seen
    }

    /// Forgets the window, first putting one this scrolled back to its live end, if it still
    /// holds the pid and is on the alternate screen. Tried once.
    fn let_go(&mut self) {
        let deadline = self.parts.deadline;
        if let Some(mut bound) = self.bound.take().filter(|b| b.scrolled)
            && bound.look(deadline)
            && bound.alternate
        {
            bound.remote.send_key(bound.id, TO_END, deadline).ok();
        }
    }

    /// The screen of `pid`'s window as an `Input::Screen`, binding to it first if need be.
    /// `None` for one read by itself that holds nothing new. `asked` says the app asked.
    fn read(&mut self, pid: u32, asked: bool) -> Option<Input> {
        let begun = Instant::now();
        let settle = self.parts.settle;
        let result = self.screen(pid);
        if let Ok(screen) = &result {
            let pass = self.echo.read(screen, begun, settle, asked);
            // A step not yet drawn is owed a read once it is, whatever ended the others.
            if let Some(&(at, _)) = self.settling.front() {
                self.echo.sooner(at + settle);
            }
            if !pass {
                return None;
            }
        } else {
            self.let_go();
            self.echo.drop_all();
        }
        Some(Input::Screen { pid, result })
    }

    fn screen(&mut self, pid: u32) -> Result<ScreenText, &'static str> {
        let deadline = self.parts.deadline;
        if self.bound.as_ref().is_some_and(|b| b.pid != pid) {
            self.let_go();
        }
        let mut bound = match self.bound.take() {
            Some(mut bound) => {
                if !bound.look(deadline) {
                    return Err(WINDOW_GONE);
                }
                bound
            }
            None => self.find(pid)?,
        };
        // Asked before the read, which must not count a step settling while it runs.
        let after = self.drawn();
        let text = bound.remote.screen_text(bound.id, deadline);
        let text = text.map(|text| parse_screen(&text, bound.number));
        if let Ok(screen) = &text {
            bound.rows = screen.rows.len();
        }
        let alternate = bound.alternate;
        self.bound = Some(bound);
        let mut screen = text.map_err(|_| NO_ANSWER)?;
        screen.scrolls = alternate;
        screen.after = after;
        Ok(screen)
    }

    /// The window that has `pid` in its foreground, in the session's own kitty if that
    /// listens, else in the main one.
    fn find(&mut self, pid: u32) -> Result<Bound, &'static str> {
        let p = &self.parts;
        let env = kitty_env(pid, p.procs.as_ref());
        let (remote, hint) = match instance_socket(&env, &p.tmpdir, p.own_uid) {
            Some(path) => (Remote::new(path, p.own_uid), env.window_id),
            // Window ids are counted per instance, and this may be another one.
            None => (p.remote.clone().ok_or(REMOTE_IS_OFF)?, None),
        };
        let found = |w: &Window| (w.id, on_alternate(w), w.cells);
        let named = hint.and_then(|id| {
            let windows = remote.ls_window(id, p.deadline).ok()?;
            window_of(&windows, pid, Some(id)).map(found)
        });
        let (id, alternate, cells) = if let Some(named) = named {
            named
        } else {
            let windows = remote.ls(p.deadline).map_err(|_| NO_ANSWER)?;
            window_of(&windows, pid, None).map(found).ok_or(NO_WINDOW)?
        };
        self.last += 1;
        Ok(Bound {
            pid,
            id,
            remote,
            number: self.last,
            alternate,
            cells,
            rows: 0,
            scrolled: false,
        })
    }

    /// The window numbered `window`, checked again and taken out of its place: it goes back
    /// only after a send that worked.
    fn checked(&mut self, pid: u32, window: u64) -> Result<Bound, &'static str> {
        let bound = self.bound.take();
        let mut bound = bound
            .filter(|b| b.pid == pid && b.number == window)
            .ok_or(MOVED)?;
        if !bound.look(self.parts.deadline) {
            return Err(WINDOW_GONE);
        }
        Ok(bound)
    }

    /// Sends `what` to the window numbered `window`, after checking it again.
    fn send(&mut self, pid: u32, window: u64, what: &Typed) -> Result<(), &'static str> {
        let deadline = self.parts.deadline;
        let mut bound = self.checked(pid, window)?;
        let (remote, id) = (&bound.remote, bound.id);
        let sent = match what {
            Typed::Key(Key::Char(c)) if !c.is_control() => {
                remote.send_text(id, c.encode_utf8(&mut [0; 4]), false, deadline)
            }
            Typed::Key(key) => match key_name(*key) {
                Some(name) => remote.send_key(id, &name, deadline),
                None => Ok(()),
            },
            Typed::Paste(text) => {
                if text.len() > MAX_PASTE {
                    return Err(PASTE_TOO_LONG);
                }
                remote.send_text(id, &pasted(text), true, deadline)
            }
            Typed::Click {
                at,
                button,
                pressed,
            } => {
                let inside = bound.cells.is_some_and(|(c, r)| at.0 < c && at.1 < r);
                if !(bound.alternate && inside) {
                    self.bound = Some(bound);
                    return Ok(());
                }
                remote.send_text(id, &click(*at, *button, *pressed), false, deadline)
            }
        };
        sent.map_err(|_| NO_ANSWER)?;
        bound.scrolled |= bound.alternate && matches!(what, Typed::Key(Key::PageUp));
        self.bound = Some(bound);
        self.echo.sent(Instant::now(), self.parts.settle);
        Ok(())
    }

    /// Asks the program in the window numbered `window` to scroll by `steps`, after checking
    /// it again.
    pub(super) fn scroll(
        &mut self,
        pid: u32,
        window: u64,
        steps: Pending,
    ) -> Result<(), &'static str> {
        if steps.is_nothing() {
            return Ok(());
        }
        let deadline = self.parts.deadline;
        let mut bound = self.checked(pid, window)?;
        if !bound.alternate || !(bound.scrolled || steps.is_up()) {
            self.bound = Some(bound);
            return Ok(());
        }
        let (remote, id) = (&bound.remote, bound.id);
        let sent = match steps {
            Pending::Lines(count) => {
                // A third of the way down is the transcript, clear of the prompt.
                let row = (bound.rows / 3).max(1);
                remote.send_text(id, &scroll::wheel(count, row), false, deadline)
            }
            Pending::Pages(count) => remote.send_keys(id, &scroll::page_keys(count), deadline),
            Pending::End => remote.send_key(id, TO_END, deadline),
        };
        sent.map_err(|_| NO_ANSWER)?;
        bound.scrolled = steps != Pending::End;
        self.bound = Some(bound);
        // Not put off by each further step, so that a long scroll is seen as it goes.
        self.echo.sooner(Instant::now() + self.parts.settle);
        Ok(())
    }
}

/// A button going down or up on the cell `at`, as the SGR report a program reading the mouse
/// gets.
fn click(at: (u16, u16), button: u8, pressed: bool) -> String {
    let (col, row) = (u32::from(at.0) + 1, u32::from(at.1) + 1);
    let end = if pressed { 'M' } else { 'm' };
    format!("\x1b[<{button};{col};{row}{end}")
}

/// `text` with no control character but newline, return and tab, so that nothing in it can
/// end the paste early or act as a command.
fn pasted(text: &str) -> String {
    let kept = |c: &char| !c.is_control() || matches!(c, '\n' | '\r' | '\t');
    text.chars().filter(kept).collect()
}

/// `key` as kitty names it; `None` for a character, which is sent as text, and for a control
/// key that is not a letter.
fn key_name(key: Key) -> Option<String> {
    let name = match key {
        Key::Enter => "enter",
        Key::Tab => "tab",
        Key::BackTab => "shift+tab",
        Key::Esc => "escape",
        Key::Backspace => "backspace",
        Key::Up => "up",
        Key::Down => "down",
        Key::Left => "left",
        Key::Right => "right",
        Key::PageUp => "page_up",
        Key::PageDown => "page_down",
        Key::End => "end",
        Key::CtrlC => "ctrl+c",
        Key::Ctrl(c) => return c.is_ascii_lowercase().then(|| format!("ctrl+{c}")),
        Key::Held(mods, base) => return Some(held_name(mods, base)),
        Key::Char(_) => return None,
    };
    Some(name.to_string())
}

/// A key with modifiers as kitty names it, such as `alt+enter`. kitty then encodes it as the
/// program in the window has asked keys to be.
fn held_name(mods: Mods, base: Base) -> String {
    let named = |name: &str| name.to_string();
    let key = match base {
        Base::Char(' ') => named("space"),
        // `+` joins the parts of a name.
        Base::Char('+') => named("plus"),
        Base::Char(c) => c.to_string(),
        Base::Enter => named("enter"),
        Base::Tab => named("tab"),
        Base::Esc => named("escape"),
        Base::Backspace => named("backspace"),
        Base::Insert => named("insert"),
        Base::Delete => named("delete"),
        Base::Home => named("home"),
        Base::End => named("end"),
        Base::Up => named("up"),
        Base::Down => named("down"),
        Base::Left => named("left"),
        Base::Right => named("right"),
        Base::PageUp => named("page_up"),
        Base::PageDown => named("page_down"),
    };
    let held = [
        (Mods::CTRL, "ctrl+"),
        (Mods::ALT, "alt+"),
        (Mods::SHIFT, "shift+"),
        (Mods::SUPER, "super+"),
    ];
    let mods = held.iter().filter(|(m, _)| mods.has(*m)).map(|(_, n)| *n);
    mods.chain([key.as_str()]).collect()
}
