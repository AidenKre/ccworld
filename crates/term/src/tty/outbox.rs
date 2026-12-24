//! The one way bytes reach the terminal while ccworld holds it: a thread of its own makes the
//! blocking writes, so that a terminal that stops reading holds up that thread and nothing else.
//! It takes one write at a time and nothing is queued behind it: while one is under way the
//! caller skips what it would have written (docs/decisions/0185).
//!
//! Not `O_NONBLOCK`: it belongs to the open file, which the shell and every program it starts
//! share.
//!
//! Must not know: what the bytes mean.

use std::io::{self, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use super::{NOT_READY_WAIT, write_all_within};
use crate::WriteTimer;

/// How old a write may grow before the terminal counts as not reading, and how long
/// [`Outbox::post`] waits for its own. A terminal that reads takes a frame in a few
/// milliseconds; past a quarter of a tick it is not keeping up. Tests use a long one, so that
/// a loaded machine does not pass for a terminal that stopped reading.
const GRACE: Duration = Duration::from_millis(if cfg!(test) { 10_000 } else { 50 });

/// How long [`Outbox::hand`] waits for its write: not at all, as the caller has the next frame
/// to compose. Tests wait, so that what they read next has arrived, unless they `hurry`.
const FRAME_WAIT: Duration = Duration::from_millis(if cfg!(test) { 10_000 } else { 0 });

/// How long the writes made through [`Write`], those of the start and the exit, wait.
const LAST_GRACE: Duration = Duration::from_secs(2);

/// The thread never gives a write up for hearing "not ready": it holds up nobody, and giving
/// up would leave half a sequence on the screen.
const PATIENCE: Duration = Duration::from_hours(365 * 24);

/// The writer thread as the adapter holds it.
pub(crate) struct Outbox {
    /// The write to make, and whether to free its buffer once made.
    jobs: Sender<(Vec<u8>, bool)>,
    /// The same bytes back, and how writing them went.
    done: Receiver<(Vec<u8>, io::Result<()>)>,
    /// When the write under way was handed over; none while there is none.
    busy: Option<Instant>,
    /// The buffer of a write that ended after its caller had stopped waiting.
    spare: Vec<u8>,
    /// Why a write that ended after its caller had stopped waiting failed.
    failed: Option<io::Error>,
    /// [`GRACE`].
    grace: Duration,
    /// [`FRAME_WAIT`].
    frame_wait: Duration,
    /// [`LAST_GRACE`], and nothing once a write through [`Write`] has waited it out.
    last_grace: Duration,
    /// Who the thread tells how long each write took, once somebody asks.
    timer: Arc<OnceLock<WriteTimer>>,
}

impl Outbox {
    /// Starts the thread that writes to `out`. It ends once this is dropped and the write
    /// under way, if any, has ended; a process that exits first takes it along.
    pub(crate) fn new(mut out: Box<dyn Write + Send>) -> io::Result<Outbox> {
        let (jobs, taken) = mpsc::channel::<(Vec<u8>, bool)>();
        let (finished, done) = mpsc::channel();
        let timer = Arc::new(OnceLock::<WriteTimer>::new());
        let told = Arc::clone(&timer);
        thread::Builder::new()
            .name("ccworld-tty".to_string())
            .spawn(move || {
                for (mut bytes, free) in taken {
                    let asked = told.get().map(|tell| (tell, Instant::now()));
                    let written = write_all_within(&mut out, &bytes, PATIENCE, NOT_READY_WAIT);
                    // Before `send`: whoever waits for this write then finds it counted.
                    if let Some((tell, begun)) = asked {
                        tell(begun.elapsed());
                    }
                    if free {
                        bytes = Vec::new();
                    }
                    if finished.send((bytes, written)).is_err() {
                        return;
                    }
                }
            })?;
        Ok(Outbox {
            jobs,
            done,
            busy: None,
            spare: Vec::new(),
            failed: None,
            grace: GRACE,
            frame_wait: FRAME_WAIT,
            last_grace: LAST_GRACE,
            timer,
        })
    }

    /// Has the thread tell `timer` how long each write from now on took. The first one asked
    /// for stays.
    pub(crate) fn time_writes(&self, timer: WriteTimer) {
        self.timer.set(timer).ok();
    }

    /// Whether no write is under way.
    pub(crate) fn idle(&mut self) -> bool {
        self.idle_within(Duration::ZERO)
    }

    /// Whether the terminal is reading: false only once the write under way is older than
    /// 50 ms.
    pub(crate) fn reading(&mut self) -> bool {
        self.idle() || self.left() > Duration::ZERO
    }

    /// The buffer of an ended write that nobody has had back yet, empty of room when there is
    /// none. It holds the bytes that were written, unless it was to be freed.
    pub(crate) fn take_back(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.spare)
    }

    /// Why an earlier write failed, told once.
    pub(crate) fn take_failure(&mut self) -> io::Result<()> {
        self.failed.take().map_or(Ok(()), Err)
    }

    /// Whether a write ended in a failure that [`Outbox::take_failure`] has yet to tell.
    pub(crate) fn has_failed(&self) -> bool {
        self.failed.is_some()
    }

    /// Writes `bytes`, waiting a moment for the write to end. One that ends in time gives
    /// `bytes` back as they were, with its result. One that does not leaves `bytes` empty and
    /// is under way, whole, until the terminal reads it; its failure is kept for
    /// [`Outbox::take_failure`]. A write already under way is waited for until it is as old
    /// as that moment; if it is still under way then, fails with `WouldBlock`, writing nothing.
    pub(crate) fn post(&mut self, bytes: &mut Vec<u8>) -> io::Result<()> {
        if !self.idle_within(self.left()) {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.send(bytes, false, self.grace)
    }

    /// Hands `bytes` over to be written and returns without waiting, leaving `bytes` empty:
    /// the buffer comes back through [`Outbox::take_back`] and a failure through
    /// [`Outbox::take_failure`]. With `free` the buffer's room is not wanted again, and the
    /// write is waited for as [`Outbox::post`] does. Fails with `WouldBlock`, writing
    /// nothing, while a write is under way.
    pub(crate) fn hand(&mut self, bytes: &mut Vec<u8>, free: bool) -> io::Result<()> {
        if !self.idle() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        // Megabytes to be freed: left alive while the loop went on, they cost 0.85 MB of
        // footprint for the rest of the run at 680 x 200.
        let wait = if free { self.grace } else { self.frame_wait };
        self.send(bytes, free, wait)
    }

    /// Gives `bytes` to the idle thread and waits at most `wait` for their write to end.
    fn send(&mut self, bytes: &mut Vec<u8>, free: bool, wait: Duration) -> io::Result<()> {
        self.jobs
            .send((std::mem::take(bytes), free))
            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
        let handed = Instant::now();
        if wait > Duration::ZERO {
            match self.done.recv_timeout(wait) {
                Ok((back, written)) => {
                    *bytes = back;
                    return written;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        self.busy = Some(handed);
        Ok(())
    }

    /// How much of its moment the write under way has left; none without one.
    fn left(&self) -> Duration {
        self.busy
            .map_or(Duration::ZERO, |at| self.grace.saturating_sub(at.elapsed()))
    }

    /// [`Outbox::idle`], after waiting at most `wait` for the write under way.
    fn idle_within(&mut self, wait: Duration) -> bool {
        if self.busy.is_some() {
            match self.done.recv_timeout(wait) {
                Ok((back, written)) => {
                    self.busy = None;
                    self.spare = back;
                    // Kept over a later success: nobody has been told yet.
                    if let Err(e) = written {
                        self.failed = Some(e);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.busy = None;
                    self.failed = Some(io::ErrorKind::BrokenPipe.into());
                }
            }
        }
        self.busy.is_none()
    }

    /// Waits for the write under way for the sake of a write through [`Write`]; `TimedOut`
    /// once the terminal has not read for that long, and at once from then on.
    fn wait_out(&mut self) -> io::Result<()> {
        if !self.idle_within(self.last_grace) {
            self.last_grace = Duration::ZERO;
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.take_failure()
    }

    /// Has [`Outbox::hand`] wait this long for its write, for a test that reads what was
    /// written.
    #[cfg(any(test, feature = "testutil"))]
    pub(crate) fn wait_for_frames(&mut self, wait: Duration) {
        self.frame_wait = wait;
    }

    /// Waits this long, and no longer, for a write it must see end, and not at all for a
    /// frame's: the terminal counts as not reading as soon as any write is under way.
    #[cfg(test)]
    pub(crate) fn hurry(&mut self, wait: Duration) {
        self.grace = Duration::ZERO;
        self.frame_wait = Duration::ZERO;
        self.last_grace = wait;
    }

    /// Counts a write under way as reading for `grace`.
    #[cfg(test)]
    pub(crate) fn patient(&mut self, grace: Duration) {
        self.grace = grace;
    }
}

/// For the writes that must be on the terminal before the next step: each returns once it is,
/// or fails after two seconds of a terminal that does not read.
impl Write for Outbox {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.wait_out()?;
        self.post(&mut buf.to_vec())?;
        self.wait_out()?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
