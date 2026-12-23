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
use std::thread;
use std::time::Duration;

use super::{NOT_READY_WAIT, write_all_within};

/// How long [`Outbox::post`] waits for its write to end. A terminal that reads takes a frame
/// in a few milliseconds, and the wait then ends with the write; past this it is not keeping
/// up. A quarter of a tick. Tests use a long one, so that a loaded machine does not pass for a
/// terminal that stopped reading.
const GRACE: Duration = Duration::from_millis(if cfg!(test) { 10_000 } else { 50 });

/// How long the writes made through [`Write`], those of the start and the exit, wait.
const LAST_GRACE: Duration = Duration::from_secs(2);

/// The thread never gives a write up for hearing "not ready": it holds up nobody, and giving
/// up would leave half a sequence on the screen.
const PATIENCE: Duration = Duration::from_hours(365 * 24);

/// The writer thread as the adapter holds it.
pub(crate) struct Outbox {
    /// The write to make.
    jobs: Sender<Vec<u8>>,
    /// The same bytes back, and how writing them went.
    done: Receiver<(Vec<u8>, io::Result<()>)>,
    /// A write is under way.
    busy: bool,
    /// Why a write that ended after its caller had stopped waiting failed.
    failed: Option<io::Error>,
    /// [`GRACE`].
    grace: Duration,
    /// [`LAST_GRACE`], and nothing once a write through [`Write`] has waited it out.
    last_grace: Duration,
}

impl Outbox {
    /// Starts the thread that writes to `out`. It ends once this is dropped and the write
    /// under way, if any, has ended; a process that exits first takes it along.
    pub(crate) fn new(mut out: Box<dyn Write + Send>) -> io::Result<Outbox> {
        let (jobs, taken) = mpsc::channel::<Vec<u8>>();
        let (finished, done) = mpsc::channel();
        thread::Builder::new()
            .name("ccworld-tty".to_string())
            .spawn(move || {
                for bytes in taken {
                    let written = write_all_within(&mut out, &bytes, PATIENCE, NOT_READY_WAIT);
                    if finished.send((bytes, written)).is_err() {
                        return;
                    }
                }
            })?;
        Ok(Outbox {
            jobs,
            done,
            busy: false,
            failed: None,
            grace: GRACE,
            last_grace: LAST_GRACE,
        })
    }

    /// Whether no write is under way.
    pub(crate) fn idle(&mut self) -> bool {
        self.idle_within(Duration::ZERO)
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
    /// [`Outbox::take_failure`]. Fails with `WouldBlock`, writing nothing, while one is.
    pub(crate) fn post(&mut self, bytes: &mut Vec<u8>) -> io::Result<()> {
        if !self.idle() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.jobs
            .send(std::mem::take(bytes))
            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
        match self.done.recv_timeout(self.grace) {
            Ok((back, written)) => {
                *bytes = back;
                written
            }
            Err(RecvTimeoutError::Timeout) => {
                self.busy = true;
                Ok(())
            }
            Err(RecvTimeoutError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }

    /// [`Outbox::idle`], after waiting at most `wait` for the write under way.
    fn idle_within(&mut self, wait: Duration) -> bool {
        if self.busy {
            match self.done.recv_timeout(wait) {
                Ok((_, written)) => {
                    self.busy = false;
                    self.failed = written.err();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.busy = false;
                    self.failed = Some(io::ErrorKind::BrokenPipe.into());
                }
            }
        }
        !self.busy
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

    /// Waits this long, and no longer, for any write.
    #[cfg(test)]
    pub(crate) fn hurry(&mut self, grace: Duration) {
        self.grace = grace;
        self.last_grace = grace;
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
