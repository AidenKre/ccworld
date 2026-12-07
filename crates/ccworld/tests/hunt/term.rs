//! The terminal a random run drives: every write is played on a strict screen, replies to
//! switches and focus checks come on the next poll, the size can change, raw bytes are read
//! through the real decoder in reads cut where the run says, and the terminal can be made to
//! fail the way a real one does.
//!
//! Must not know: sessions, the app or the clock.

use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use ccworld::world::rng::Rng;
use ccworld_term::diff::diff;
use ccworld_term::input::Decoder;
use ccworld_term::kitty::put_back;
use ccworld_term::notify::notification_bytes;
use ccworld_term::testutil::Screen;
use ccworld_term::tty::{ENTER, Runner};
use ccworld_term::{Caps, Frame, Input, Notification, Terminal};

use crate::steps::{Fault, FocusMode};

/// A `stty` that is never run: the hunt saves no terminal mode, so `put_back` has none to restore.
struct NoStty;

impl Runner for NoStty {
    fn run(&self, _args: &[&str]) -> io::Result<String> {
        Err(io::Error::other("no stty in a run"))
    }
}

/// The id of a notice the app never sent.
const UNKNOWN_NOTICE: &str = "ccw-999999";

/// How the bytes of one step reach the decoder: one entry per poll, each the reads that arrive
/// together; an entry with no reads is a poll with nothing new, which flushes the decoder.
type Polls = Vec<Vec<Vec<u8>>>;

/// Cuts `bytes` into at most five reads at places drawn from `cut`, spreads the reads over polls
/// (a new poll before each read half the time), and puts a poll with nothing new between two
/// polls one time in four, so that an escape may be left alone long enough to be given up on.
pub(crate) fn polls(bytes: &[u8], cut: u64) -> Polls {
    let mut r = Rng::new(cut);
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    let mut at: Vec<usize> = Vec::new();
    for _ in 1..=r.below(5) {
        if len > 1 {
            at.push(1 + usize::try_from(r.below(len - 1)).unwrap_or(0));
        }
    }
    at.sort_unstable();
    at.dedup();
    let mut reads = Vec::new();
    let mut from = 0;
    for to in at.into_iter().chain([bytes.len()]) {
        reads.push(bytes[from..to].to_vec());
        from = to;
    }
    let mut out: Polls = Vec::new();
    for read in reads {
        if out.is_empty() || r.below(2) == 0 {
            if !out.is_empty() && r.below(2) == 0 {
                out.push(Vec::new());
            }
            out.push(vec![read]);
        } else if let Some(last) = out.last_mut() {
            last.push(read);
        }
    }
    out
}

/// Whether the terminal takes frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Present {
    /// Every frame is taken.
    Works,
    /// The next frame is refused.
    RefuseNext,
    /// A frame was refused, so the run is over.
    Refused,
}

/// A terminal of `size` cells with a screen behind it.
pub(crate) struct HuntTerm {
    size: (u16, u16),
    pub(crate) screen: Screen,
    shown: Option<Frame>,
    replies: VecDeque<Input>,
    pub(crate) inputs: VecDeque<Input>,
    caps: Caps,
    /// The bytes still to read, one entry per poll.
    queue: VecDeque<Vec<Vec<u8>>>,
    decoder: Decoder,
    /// Whether a switch is answered with an error.
    switch_fails: bool,
    /// Whether a notification is refused.
    notify_fails: bool,
    /// Why switching windows does not work, when it does not.
    remote: Option<String>,
    /// How a focus check is answered.
    pub(crate) focus: FocusMode,
    /// Whether a focus check is in flight and will never be answered.
    unanswered: bool,
    /// Whether the next frame is refused, or one was.
    present: Present,
    /// The id of every notification sent, oldest first.
    sent: Vec<String>,
    /// Every write since the screen was opened, oldest first.
    pub(crate) writes: Vec<Vec<u8>>,
}

impl HuntTerm {
    /// Opens a screen of `cols` x `rows` the way the real adapter does: `ENTER` first.
    pub(crate) fn new(cols: u16, rows: u16) -> HuntTerm {
        let mut t = HuntTerm {
            size: (cols, rows),
            screen: Screen::new(cols, rows),
            shown: None,
            replies: VecDeque::new(),
            inputs: VecDeque::new(),
            caps: Caps::default(),
            queue: VecDeque::new(),
            decoder: Decoder::new(),
            switch_fails: false,
            notify_fails: false,
            remote: None,
            focus: FocusMode::Empty,
            unanswered: false,
            present: Present::Works,
            sent: Vec::new(),
            writes: Vec::new(),
        };
        t.write(ENTER);
        t
    }

    /// Whether a frame was refused: the run is over.
    pub(crate) fn refused(&self) -> bool {
        self.present == Present::Refused
    }

    /// The terminal reports `caps` from now on.
    pub(crate) fn set_caps(&mut self, caps: Caps) {
        self.caps = caps;
    }

    /// `bytes` arrive on the input over the next polls, cut as `cut` says.
    pub(crate) fn feed(&mut self, bytes: &[u8], cut: u64) {
        self.queue.extend(polls(bytes, cut));
    }

    /// The terminal changes behaviour as `fault` says.
    pub(crate) fn fault(&mut self, fault: &Fault) {
        match fault {
            Fault::SwitchFails(on) => self.switch_fails = *on,
            Fault::NotifyFails(on) => self.notify_fails = *on,
            Fault::Remote(words) => self.remote = Some(words.clone()).filter(|w| !w.is_empty()),
            Fault::Focus(mode) => {
                self.focus = *mode;
                self.unanswered = false;
            }
            Fault::PresentFails => self.present = Present::RefuseNext,
            Fault::TextScale => {}
        }
    }

    /// A click on the `n`th notification sent, counting round, or on one never sent when none was.
    pub(crate) fn click(&mut self, n: usize) {
        let id = match self.sent.len() {
            0 => UNKNOWN_NOTICE.to_string(),
            len => self.sent[n % len].clone(),
        };
        self.inputs.push_back(Input::NotificationClicked { id });
    }

    fn write(&mut self, bytes: &[u8]) {
        self.screen.play(bytes);
        self.writes.push(bytes.to_vec());
    }

    /// Gives the screen back by the adapter's own restore (`put_back`, which `Kitty` runs on
    /// drop), so that rule 8 judges what the real terminal is given, not a copy of it.
    pub(crate) fn close(&mut self) {
        let mut out = Vec::new();
        put_back(&mut out, &NoStty, None);
        self.write(&out);
    }

    /// The window becomes `cols` x `rows` and the app is told by a resize report. A new size
    /// gives a new blank screen in the alternate screen and the writes counted afresh, and the
    /// answer is true; the same size changes nothing on the screen.
    pub(crate) fn resize(&mut self, cols: u16, rows: u16) -> bool {
        self.inputs.push_back(Input::Resize { cols, rows });
        // The real adapter forgets the frame it showed on every resize report, even one that
        // comes back to the old size, so the next frame is painted whole.
        self.shown = None;
        if self.size == (cols, rows) {
            return false;
        }
        self.size = (cols, rows);
        self.screen = Screen::new(cols, rows);
        self.writes.clear();
        self.write(ENTER);
        true
    }
}

impl Terminal for HuntTerm {
    fn size(&self) -> (u16, u16) {
        self.size
    }

    fn caps(&self) -> Caps {
        self.caps
    }

    fn poll_input(&mut self, _timeout: Duration) -> Vec<Input> {
        let mut out: Vec<Input> = self
            .replies
            .drain(..)
            .chain(self.inputs.drain(..))
            .collect();
        match self.queue.pop_front().filter(|reads| !reads.is_empty()) {
            Some(reads) => {
                for read in reads {
                    out.extend(self.decoder.feed(&read));
                }
            }
            // The real adapter gives up on a half-read sequence when a wait ends with nothing new.
            None => out.extend(self.decoder.flush()),
        }
        out
    }

    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        if self.present == Present::RefuseNext {
            self.present = Present::Refused;
            return Err(io::Error::other("the terminal refused the frame"));
        }
        let mut out = Vec::new();
        diff(self.shown.as_ref(), frame, self.caps(), &mut out);
        if !out.is_empty() {
            self.write(&out);
        }
        self.shown = Some(frame.clone());
        Ok(())
    }

    fn notify(&mut self, n: &Notification) -> io::Result<()> {
        let bytes = notification_bytes(n)?;
        if self.notify_fails {
            return Err(io::Error::other("the terminal refused the notification"));
        }
        self.sent.push(n.id.clone());
        self.write(&bytes);
        Ok(())
    }

    fn focus_session(&mut self, pid: u32) {
        let result = if self.switch_fails {
            Err("no window answers".to_string())
        } else {
            Ok(())
        };
        self.replies.push_back(Input::Switched { pid, result });
    }

    fn request_focused(&mut self, pids: &[u32]) {
        // A check asked while one is in flight is dropped, as the real adapter does.
        if self.unanswered {
            return;
        }
        match self.focus {
            FocusMode::Empty => self.replies.push_back(Input::Focused { pids: Vec::new() }),
            FocusMode::Own => self.replies.push_back(Input::Focused {
                pids: pids.to_vec(),
            }),
            FocusMode::Never => self.unanswered = true,
        }
    }

    fn remote_status(&self) -> Option<String> {
        self.remote.clone()
    }

    fn signalled(&self) -> Option<i32> {
        None
    }
}

#[cfg(test)]
mod tests;
