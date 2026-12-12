//! `Kitty`, the `Terminal` for kitty: raw mode, the text-size probe, diffed frames, decoded
//! input, notifications, and the terminal put back on drop or after a panic. Remote calls
//! go to a `Worker`.
//!
//! Must not know: the app's types.

use crate::diff::{diff, diff_cells};
use crate::input::Decoder;
use crate::notify::notification_bytes;
use crate::textsize::{PROBE, scale_supported};
use crate::tty::{
    ENTER, LEAVE, MARK, Runner, UNMARK, restore, save_and_raw, size, write_all_blocking,
};
use crate::worker::Worker;
use crate::{Caps, Frame, Input, Notification, PresentStats, Terminal};
use signal_hook::consts::{SIGHUP, SIGQUIT, SIGTERM};
use std::collections::VecDeque;
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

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
        Ok(Parts {
            out: Box::new(io::stdout()),
            incoming,
            runner,
            probe_timeout: PROBE_TIMEOUT,
            signalled,
        })
    }
}

/// Makes SIGTERM, SIGHUP and SIGQUIT store their number in `number` instead of ending the
/// process, so the loop can return and `Kitty`'s drop can put the terminal back. The handler
/// does nothing else: restoring from inside it would not be safe. A second signal of the same kind,
/// arriving once the first has been stored, ends the process with status 1, so a loop that hangs
/// cannot ignore a kill, and it leaves the first number in place. A signal of another kind
/// stores its own number over the first, since the flag API has no store-if-zero;
/// `first_signal` keeps the first number once it has been read.
pub fn register_signals(number: &Arc<AtomicUsize>) -> io::Result<()> {
    for signal in [SIGTERM, SIGHUP, SIGQUIT] {
        // One flag per signal: a different signal arriving before the loop has returned must
        // not end the process ahead of the restore.
        let seen = Arc::new(AtomicBool::new(false));
        // Registered before the setters so that the first signal finds `seen` clear.
        signal_hook::flag::register_conditional_shutdown(signal, 1, Arc::clone(&seen))?;
        signal_hook::flag::register_usize(
            signal,
            Arc::clone(number),
            usize::try_from(signal).unwrap_or(0),
        )?;
        signal_hook::flag::register(signal, Arc::clone(&seen))?;
    }
    Ok(())
}

/// The number in `number`, 0 being none, except that once one has been read it is kept in
/// `first` and returned from then on, so a signal of another kind arriving later cannot change
/// it. Two signals of different kinds that both arrive before the first read give the later.
pub fn first_signal(number: &AtomicUsize, first: &OnceLock<i32>) -> Option<i32> {
    if let Some(kept) = first.get() {
        return Some(*kept);
    }
    let now = i32::try_from(number.load(Ordering::SeqCst))
        .ok()
        .filter(|n| *n != 0)?;
    Some(*first.get_or_init(|| now))
}

/// Ends the process as `signo` would have, with the default action for it (so a shell sees a
/// kill by that signal). Returns only when that is not possible; the caller then exits with
/// 128 + `signo`. Call it after the terminal has been put back.
pub fn end_by_signal(signo: i32) {
    signal_hook::low_level::emulate_default_handler(signo).ok();
}

/// The kitty terminal, in raw mode on the alternate screen from `start` until dropped.
pub struct Kitty {
    /// Where escape bytes go.
    out: Box<dyn Write + Send>,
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
}

impl Kitty {
    /// Saves the terminal's settings and switches to raw mode, reads the size, enters the full
    /// screen and probes for scaled text, waiting at most `parts.probe_timeout` for the
    /// answers; none in time means no scaled text. Input that arrives during the probe is
    /// kept for `poll_input`. On failure the terminal is put back as it was.
    pub fn start(parts: Parts) -> io::Result<Kitty> {
        let mut kitty = Kitty {
            out: parts.out,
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
        };
        // From here every early return drops `kitty`, which leaves the full screen and
        // restores whatever was saved.
        kitty.saved = Some(save_and_raw(kitty.runner.as_ref())?);
        if let Some(size) = size(kitty.runner.as_ref()) {
            kitty.size = size;
        }
        write_all_blocking(&mut kitty.out, &[ENTER, MARK, PROBE].concat())?;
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
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if thread::current().id() == owner {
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
        loop {
            let left = timeout.saturating_sub(begun.elapsed());
            // Waits are cut to `IDLE` so a partial sequence is given up on in time; once
            // something is ready, only what has already arrived is taken.
            let wait = if self.pending.is_empty() {
                left.min(IDLE)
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
        if self.dirty.swap(false, Ordering::SeqCst) {
            self.prev = None;
        }
        self.buf.clear();
        let cells = diff(self.prev.as_ref(), frame, self.caps, &mut self.buf);
        self.last = PresentStats {
            bytes: self.buf.len() as u64,
            cells: cells as u64,
        };
        if self.buf.is_empty() {
            return Ok(());
        }
        let written = write_all_blocking(&mut self.out, &self.buf);
        match (&written, &mut self.prev) {
            // A failed write leaves the screen unknown, so the next frame repaints it all.
            (Err(_), _) => self.prev = None,
            (Ok(()), Some(prev)) => prev.clone_from(frame),
            (Ok(()), None) => self.prev = Some(frame.clone()),
        }
        written
    }

    fn present_touched(&mut self, frame: &Frame, cells: &[(u16, u16)]) -> io::Result<()> {
        if self.dirty.load(Ordering::SeqCst) {
            return self.present(frame);
        }
        self.buf.clear();
        let wrote = self
            .prev
            .as_ref()
            .and_then(|prev| diff_cells(prev, frame, cells, self.caps, &mut self.buf));
        let Some(count) = wrote else {
            return self.present(frame);
        };
        self.last = PresentStats {
            bytes: self.buf.len() as u64,
            cells: count as u64,
        };
        if self.buf.is_empty() {
            return Ok(());
        }
        let written = write_all_blocking(&mut self.out, &self.buf);
        match (&written, &mut self.prev) {
            (Ok(()), Some(prev)) => {
                for &(col, row) in cells {
                    if let Some(cell) = frame.get(col, row) {
                        prev.set(col, row, cell);
                    }
                }
            }
            _ => self.prev = None,
        }
        written
    }

    fn last_present(&self) -> PresentStats {
        self.last
    }

    fn notify(&mut self, n: &Notification) -> io::Result<()> {
        let bytes = notification_bytes(n)?;
        write_all_blocking(&mut self.out, &bytes)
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
        match &self.worker {
            Some(worker) => worker.status(),
            None => Some(REMOTE_OFF.to_string()),
        }
    }

    fn signalled(&self) -> Option<i32> {
        first_signal(&self.signalled, &self.first_signal)
    }
}

impl Drop for Kitty {
    fn drop(&mut self) {
        if !self.restored.swap(true, Ordering::SeqCst) {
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

/// How long standard input must stay quiet before the exit goes on: a report the terminal
/// had already sent when `LEAVE` switched them off arrives within this.
const EXIT_QUIET: Duration = Duration::from_millis(20);

/// The most the exit waits for input to go quiet, so a held key cannot keep it here.
const EXIT_WAIT: Duration = Duration::from_millis(200);

/// Throws away what arrives on `incoming` until it has been quiet for `quiet`, or `wait`
/// has passed. The reader thread takes it from the tty while raw mode is still on, so it is
/// neither echoed nor left for the shell.
fn read_out(incoming: &mpsc::Receiver<Incoming>, quiet: Duration, wait: Duration) {
    let begun = Instant::now();
    while begun.elapsed() < wait && incoming.recv_timeout(quiet).is_ok() {}
}

/// Writes `LEAVE` and `UNMARK` to `out`, then restores `saved` with `runner` when there is one. Failures
/// are passed over: nothing can be done about them, and the restore must still be tried.
pub fn put_back(out: &mut dyn Write, runner: &dyn Runner, saved: Option<&str>) {
    put_back_after(out, runner, saved, || {});
}

/// `put_back`, running `settle` after `LEAVE` and `UNMARK` are written and before the settings come back.
fn put_back_after(
    out: &mut dyn Write,
    runner: &dyn Runner,
    saved: Option<&str>,
    settle: impl FnOnce(),
) {
    match write_all_blocking(out, &[LEAVE, UNMARK].concat()) {
        Ok(()) | Err(_) => {}
    }
    settle();
    if let Some(saved) = saved {
        match restore(runner, saved) {
            Ok(()) | Err(_) => {}
        }
    }
}

/// `put_back`, but only on thread `owner` and only if `done` was not yet set, which it
/// then is: a panic on another thread must not take the screen from a loop still drawing.
pub fn put_back_once(
    out: &mut dyn Write,
    runner: &dyn Runner,
    saved: Option<&str>,
    (done, owner): (&AtomicBool, ThreadId),
) {
    if thread::current().id() == owner && !done.swap(true, Ordering::SeqCst) {
        put_back(out, runner, saved);
    }
}
