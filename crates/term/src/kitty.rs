//! `Kitty`, the `Terminal` for kitty: raw mode, the text-size probe, diffed frames, decoded
//! input, notifications, and the terminal put back on drop or after a panic. Remote calls
//! go to a `Worker`. Bytes go out through an `Outbox`: a frame the terminal is not ready for is
//! skipped, never queued.
//!
//! Must not know: the app's types.

use crate::graphics::{self, Sprite};
use crate::input::Decoder;
use crate::notify::notification_bytes;
use crate::textsize::{PROBE, scale_supported};
use crate::tty::outbox::Outbox;
use crate::tty::{ENTER, MARK, Runner, save_and_raw, size, write_all_blocking};
use crate::worker::Worker;
use crate::{Caps, Frame, Input, Notification, PresentStats, Terminal};
use leave::{EXIT_QUIET, EXIT_WAIT, put_back_after, read_out};
pub use leave::{put_back, put_back_once};
pub use signals::{end_by_signal, first_signal, register_signals};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

mod images;
mod leave;
mod plain;
mod room;
mod shown;
mod signals;
mod touched;

#[cfg(test)]
mod tests;

/// How long input may pause before a partial sequence is given up on: a lone Escape becomes
/// `Key::Esc`, anything else is dropped. Kitty sends a whole sequence in one write, so a gap
/// this long means the person pressed Escape on its own.
const IDLE: Duration = Duration::from_millis(50);

/// Once this many inputs are pending, `poll_input` takes no more messages and returns, so a
/// flood such as a large paste cannot keep the tick waiting; the rest stays queued for the
/// next call.
pub const MAX_DRAIN: usize = 4096;

/// The size assumed when `stty size` gives no answer, until the terminal reports one.
const FALLBACK_SIZE: (u16, u16) = (80, 24);

/// How long `open` waits for the answers to the text-size probe. Kitty answers within
/// milliseconds; only a terminal that ignores cursor reports costs this much at start-up.
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(500);

/// Why window switching does not work, while remote control is not set up.
pub const REMOTE_OFF: &str = "window switching is not set up";

/// One message on the input channel: bytes read from standard input, or the answer to a
/// remote call. Both share a channel so that `poll_input` wakes for either.
#[derive(Debug)]
pub enum Incoming {
    /// Raw bytes from standard input, to be decoded, with the time the reader thread read
    /// them: a queued chunk is taken later, and only the read time shows how far apart two
    /// keys were typed.
    Bytes(Vec<u8>, Instant),
    /// An answer that is already an `Input`, passed through as it is.
    Reply(Input),
}

/// What `Kitty::start` needs, so that tests can hand in fakes for every piece.
pub struct Parts {
    /// Where escape bytes go: the terminal.
    pub out: Box<dyn Write + Send>,
    /// Standard input's bytes and remote answers.
    pub incoming: mpsc::Receiver<Incoming>,
    /// Runs `stty`.
    pub runner: Box<dyn Runner>,
    /// How long to wait for the answers to the text-size probe.
    pub probe_timeout: Duration,
    /// Holds the number of the latest termination signal, 0 until one arrives; see
    /// `register_signals`.
    pub signalled: Arc<AtomicUsize>,
}

impl Parts {
    /// Parts writing to standard output, with `PROBE_TIMEOUT`, whose `signalled` number is set
    /// by SIGTERM, SIGHUP and SIGQUIT from here on (`register_signals`). Fails when a handler
    /// cannot be installed.
    pub fn stdout(
        incoming: mpsc::Receiver<Incoming>,
        runner: Box<dyn Runner>,
    ) -> io::Result<Parts> {
        let signalled = Arc::default();
        register_signals(&signalled)?;
        // A descriptor of its own: `io::stdout` has a lock, which the thread that called
        // holds for as long as the program runs.
        let out = File::from(io::stdout().as_fd().try_clone_to_owned()?);
        Ok(Parts {
            out: Box::new(out),
            incoming,
            runner,
            probe_timeout: PROBE_TIMEOUT,
            signalled,
        })
    }
}

/// The kitty terminal, in raw mode on the alternate screen from `start` until dropped.
pub struct Kitty {
    /// Where escape bytes go.
    out: Outbox,
    /// A frame was skipped, so the screen is older than the last frame the app showed.
    behind: bool,
    /// Standard input's bytes and remote answers.
    incoming: mpsc::Receiver<Incoming>,
    /// Runs `stty`.
    runner: Box<dyn Runner>,
    /// Turns standard input's bytes into `Input`s.
    decoder: Decoder,
    /// The frame on screen, or `None` when the screen's content is unknown.
    prev: Option<Frame>,
    /// What the probe found.
    caps: Caps,
    /// The size as (cols, rows).
    size: (u16, u16),
    /// The settings `stty -g` saved, restored on drop.
    saved: Option<String>,
    /// Reused for each frame's bytes.
    buf: Vec<u8>,
    /// What the last frame wrote.
    last: PresentStats,
    /// Inputs not yet returned by `poll_input`.
    pending: VecDeque<Input>,
    /// When the reader thread read the last chunk of standard input.
    last_bytes: Instant,
    /// Makes the remote calls, or `None` when remote control is not set up.
    worker: Option<Worker>,
    /// Set once the terminal has been put back, by `drop` or the panic hook.
    restored: Arc<AtomicBool>,
    /// Set by the panic hook when another thread panicked: the screen may hold text the
    /// diff does not know about.
    dirty: Arc<AtomicBool>,
    /// Messages of panics on other threads while the screen was in use, written out once the
    /// terminal is put back.
    held: Arc<Mutex<Vec<String>>>,
    /// Set by a termination signal.
    signalled: Arc<AtomicUsize>,
    /// The first number `signalled` answered; see `first_signal`.
    first_signal: OnceLock<i32>,
    /// The pictures over the cells.
    images: images::Images,
    /// What differs in a terminal that is not kitty.
    plain: plain::Plain,
}

impl Kitty {
    /// Saves the terminal's settings and switches to raw mode, reads the size, enters the full
    /// screen and probes for scaled text, waiting at most `parts.probe_timeout` for the
    /// answers; none in time means no scaled text. Input that arrives during the probe is
    /// kept for `poll_input`. On failure the terminal is put back as it was.
    pub fn start(parts: Parts) -> io::Result<Kitty> {
        let mut kitty = Kitty {
            out: Outbox::new(parts.out)?,
            behind: false,
            incoming: parts.incoming,
            runner: parts.runner,
            decoder: Decoder::new(),
            prev: None,
            caps: Caps::default(),
            size: FALLBACK_SIZE,
            saved: None,
            buf: Vec::new(),
            last: PresentStats::default(),
            pending: VecDeque::new(),
            last_bytes: Instant::now(),
            worker: None,
            restored: Arc::default(),
            dirty: Arc::default(),
            held: Arc::default(),
            signalled: parts.signalled,
            first_signal: OnceLock::new(),
            images: images::Images::default(),
            plain: plain::Plain::default(),
        };
        // From here every early return drops `kitty`, which leaves the full screen and
        // restores whatever was saved.
        kitty.saved = Some(save_and_raw(kitty.runner.as_ref())?);
        if let Some(size) = size(kitty.runner.as_ref()) {
            kitty.size = size;
        }
        // The graphics query goes first: its answer then comes before the probe's last report.
        let hello = [ENTER, MARK, graphics::QUERY, PROBE].concat();
        write_all_blocking(&mut kitty.out, &hello)?;
        let cols = kitty.probe(parts.probe_timeout);
        kitty.caps.text_scale = scale_supported(&cols);
        Ok(kitty)
    }

    /// This terminal with its remote calls (`focus_session`, `request_focused`,
    /// `remote_status`) handed to `worker`, whose answers must arrive on `Parts::incoming`.
    #[must_use]
    pub fn with_worker(mut self, worker: Worker) -> Kitty {
        self.worker = Some(worker);
        self
    }

    /// Installs a panic hook that, for a panic on the calling thread, puts the terminal back
    /// on standard output with `runner` (once, shared with `drop`) before the hook that was
    /// there runs, so the panic message lands on the normal screen. A panic on another thread
    /// is kept off the screen while the loop is still drawing: the hook then has the next
    /// `present` repaint everything and keeps the message for when the terminal is put back.
    /// Once it is put back, such a panic goes to the hook that was there.
    pub fn install_panic_hook<R: Runner + Sync + 'static>(&self, runner: R) {
        let (saved, done) = (self.saved.clone(), Arc::clone(&self.restored));
        let (dirty, held) = (Arc::clone(&self.dirty), Arc::clone(&self.held));
        let owner = thread::current().id();
        let drew = self.images.drew();
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if thread::current().id() == owner {
                images::drop_once(&mut io::stdout(), &done, &drew);
                put_back_once(&mut io::stdout(), &runner, saved.as_deref(), (&done, owner));
                previous(info);
            } else if done.load(Ordering::SeqCst) {
                previous(info);
            } else {
                held.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(info.to_string());
                dirty.store(true, Ordering::SeqCst);
            }
        }));
    }

    /// Has each frame's write end before `present` returns, for a test that reads what was
    /// written; a write that takes longer than 10 s is left under way.
    #[cfg(any(test, feature = "testutil"))]
    pub(crate) fn wait_for_writes(&mut self) {
        self.out.wait_for_frames(Duration::from_secs(10));
    }

    /// The settings saved at start, for restoring the terminal from a panic hook.
    pub fn saved_mode(&self) -> Option<&str> {
        self.saved.as_deref()
    }

    /// Collects the columns of the first three cursor reports arriving within `timeout`.
    fn probe(&mut self, timeout: Duration) -> Vec<u16> {
        let begun = Instant::now();
        let mut cols = Vec::new();
        while cols.len() < 3 {
            let left = timeout.saturating_sub(begun.elapsed());
            let Ok(msg) = self.incoming.recv_timeout(left) else {
                break;
            };
            self.take(msg, Some(&mut cols));
        }
        cols
    }

    /// Whether no write is under way, taking back the buffer of one that has ended.
    fn idle(&mut self) -> bool {
        let idle = self.out.idle();
        let back = self.out.take_back();
        if back.capacity() > self.buf.capacity() {
            self.buf = back;
            room::give_back(&mut self.buf, false);
        }
        idle
    }

    /// Whether a frame can go out now: false while the terminal is still taking an earlier
    /// write, and then the frame is left out. Fails with why an earlier write failed, after
    /// which the screen is unknown.
    fn free(&mut self) -> io::Result<bool> {
        if !self.idle() {
            self.behind = true;
            self.last = PresentStats::default();
            return Ok(false);
        }
        self.out.take_failure().inspect_err(|_| self.prev = None)?;
        Ok(true)
    }

    /// Decodes `msg` into `pending`. Cursor reports go to `reports`, or are dropped without it.
    fn take(&mut self, msg: Incoming, mut reports: Option<&mut Vec<u16>>) {
        match msg {
            Incoming::Bytes(bytes, read) => {
                // A pause this long before the read ends whatever is pending, even when the
                // chunk sat queued through a slow tick, so a lone Escape is not joined to the
                // next key.
                if read.saturating_duration_since(self.last_bytes) >= IDLE {
                    let inputs = self.decoder.flush();
                    self.keep(inputs, reports.as_deref_mut());
                }
                self.last_bytes = read;
                let inputs = self.decoder.feed(&bytes);
                self.images.note(&self.decoder);
                self.keep(inputs, reports);
            }
            Incoming::Reply(input) => self.pending.push_back(input),
        }
    }

    /// Moves decoded `inputs` into `pending`, noting resizes on the way.
    fn keep(&mut self, inputs: Vec<Input>, mut reports: Option<&mut Vec<u16>>) {
        for input in inputs {
            match input {
                Input::CursorReport { col, .. } => {
                    if let Some(reports) = reports.as_deref_mut() {
                        reports.push(col);
                    }
                }
                Input::Resize { cols, rows } => {
                    self.size = (cols, rows);
                    // Kitty blanks or crops the screen on a size change, even one that
                    // comes back to the old size, so the next frame must repaint it all.
                    self.prev = None;
                    self.pending.push_back(input);
                }
                _ => self.pending.push_back(input),
            }
        }
    }
}

impl Terminal for Kitty {
    fn size(&self) -> (u16, u16) {
        self.size
    }

    fn caps(&self) -> Caps {
        self.caps
    }

    fn poll_input(&mut self, timeout: Duration) -> Vec<Input> {
        let begun = Instant::now();
        self.follow_signalled_size();
        loop {
            let left = timeout.saturating_sub(begun.elapsed());
            // Only a partial sequence needs a wait cut to `IDLE`, to be given up on in time;
            // once something is ready, only what has already arrived is taken.
            let wait = if self.pending.is_empty() {
                self.decoder.wait(left, IDLE)
            } else {
                Duration::ZERO
            };
            match self.incoming.recv_timeout(wait) {
                Ok(msg) => {
                    self.take(msg, None);
                    if self.pending.len() >= MAX_DRAIN {
                        break;
                    }
                }
                Err(e) => {
                    // Flushing on every idle wait also clears the decoder's discard state
                    // after an oversized sequence.
                    if self.last_bytes.elapsed() >= IDLE {
                        let inputs = self.decoder.flush();
                        self.keep(inputs, None);
                    }
                    let gone = e == RecvTimeoutError::Disconnected;
                    if gone && self.pending.is_empty() {
                        // Nothing can arrive any more; returning early would make the caller
                        // spin.
                        thread::sleep(left);
                    }
                    if gone || !self.pending.is_empty() || left <= wait {
                        break;
                    }
                }
            }
        }
        self.pending.drain(..).collect()
    }

    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        if !self.free()? {
            return Ok(());
        }
        self.behind = false;
        if self.dirty.swap(false, Ordering::SeqCst) {
            self.prev = None;
        }
        self.buf.clear();
        let size = (frame.cols(), frame.rows());
        // The diff erases the screen, and with it every image, unless it has one of this size.
        let erased = self
            .prev
            .as_ref()
            .is_none_or(|p| (p.cols(), p.rows()) != size);
        let (cells, by_damage) = shown::bytes(self.prev.as_ref(), frame, self.caps, &mut self.buf);
        self.plain.fit(&mut self.buf);
        self.images
            .append(erased, self.cell_pixels(), &mut self.buf);
        self.last = PresentStats {
            bytes: self.buf.len() as u64,
            cells: cells as u64,
        };
        if self.buf.is_empty() {
            return Ok(());
        }
        let full = room::is_full(self.prev.as_ref(), frame);
        let written = self.out.hand(&mut self.buf, full);
        // For a write that has ended already; one under way brings its buffer back later.
        room::trim(&mut self.buf, self.prev.as_ref(), frame);
        match (&written, &mut self.prev) {
            // A failed write leaves the screen unknown, so the next frame repaints it all.
            (Err(_), _) => self.prev = None,
            (Ok(()), prev) => shown::remember(prev, frame, by_damage),
        }
        written
    }

    fn present_touched(&mut self, frame: &Frame, cells: &[(u16, u16)]) -> io::Result<()> {
        touched::present(self, frame, cells)
    }

    fn cell_pixels(&self) -> Option<(u16, u16)> {
        self.images.cell(self.size)
    }

    fn set_sprites(&mut self, sprites: Vec<Sprite>) {
        self.images.set(sprites);
    }

    fn last_present(&self) -> PresentStats {
        self.last
    }

    fn notify(&mut self, n: &Notification) -> io::Result<()> {
        self.out.post(&mut notification_bytes(n)?)
    }

    fn keeping_up(&mut self) -> bool {
        self.idle();
        self.out.reading()
    }

    fn ready(&mut self) -> bool {
        self.idle()
    }

    fn focus_session(&mut self, pid: u32) {
        if let Some(worker) = &self.worker {
            return worker.switch(pid);
        }
        let result = Err(REMOTE_OFF.to_string());
        self.pending.push_back(Input::Switched { pid, result });
    }

    fn request_focused(&mut self, pids: &[u32]) {
        self.worker.iter().for_each(|w| w.ask_focused(pids));
    }

    fn request_visibility(&mut self) {
        self.worker.iter().for_each(Worker::ask_hidden);
    }

    fn remote_status(&self) -> Option<String> {
        let status = match &self.worker {
            Some(worker) => worker.status(),
            None => Some(REMOTE_OFF.to_string()),
        };
        self.plain.say_once(status, Instant::now())
    }

    fn switches_windows(&self) -> bool {
        // Only a terminal that is not kitty follows `SIGWINCH`.
        self.plain.resized.is_none()
    }

    fn signalled(&self) -> Option<i32> {
        first_signal(&self.signalled, &self.first_signal)
    }
}

impl Drop for Kitty {
    fn drop(&mut self) {
        if !self.restored.swap(true, Ordering::SeqCst) {
            images::drop_all(&mut self.out, &self.images.drew());
            let incoming = &self.incoming;
            put_back_after(
                &mut self.out,
                self.runner.as_ref(),
                self.saved.as_deref(),
                || read_out(incoming, EXIT_QUIET, EXIT_WAIT),
            );
        }
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        for message in held.iter() {
            match writeln!(self.out, "{message}").and_then(|()| self.out.flush()) {
                Ok(()) | Err(_) => {}
            }
        }
    }
}
