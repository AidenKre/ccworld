//! The background thread that keeps the token history up to date: it reads transcripts in
//! bounded chunks with sleeps between, and hands the totals over a channel. Nothing in it runs
//! on the drawing thread; the drawing thread only takes what has arrived.
//!
//! The standard library cannot lower a thread's priority, so the thread reads at most
//! [`BACKFILL_BYTES`] or [`BACKFILL_MS`] at a time and then sleeps.
//!
//! Must not know: how the history is drawn, which window shows it.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::ingest::{Budget, Collector, Pass, Progress, Settings};
use super::{History, Ledger};
use crate::clock::{Offsets, now_ms, system_date};
use crate::paths::Paths;

/// The most one backfill pass reads, in bytes.
pub const BACKFILL_BYTES: u64 = 8 << 20;

/// The longest one backfill pass runs before it sleeps, in milliseconds.
pub const BACKFILL_MS: u64 = 150;

/// How long the lock is waited for, in milliseconds: longer than a hook holds it.
const LOCK_WAIT_MS: u64 = 1_000;

/// How many instants' offsets are remembered before the memory is cleared.
const MAX_OFFSETS: usize = 4_096;

/// What the drawing thread receives: the totals without the ledger.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// All sessions' totals.
    pub history: Arc<History>,
    /// How far reading has got.
    pub progress: Progress,
    /// The earliest instant the history covers, in seconds since the epoch.
    pub earliest_s: Option<u64>,
}

/// How often the worker looks and reports.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// The sleep between passes while transcripts are still being read.
    pub backfill_nap: Duration,
    /// The sleep between passes once every transcript is read.
    pub idle_nap: Duration,
    /// The shortest time between two snapshots.
    pub send_every: Duration,
    /// The shortest time between two saves of the history file while transcripts are read.
    pub save_backfill: Duration,
    /// The shortest time between two saves once they are read.
    pub save_live: Duration,
}

impl Timing {
    /// 50 ms while reading, 10 s when idle, a snapshot at most every 2 s, a save at most every
    /// 5 s while reading and every 30 s after.
    pub const DEFAULT: Timing = Timing {
        backfill_nap: Duration::from_millis(50),
        idle_nap: Duration::from_secs(10),
        send_every: Duration::from_secs(2),
        save_backfill: Duration::from_secs(5),
        save_live: Duration::from_secs(30),
    };
}

/// What starts the thread.
pub struct Worker {
    /// Where the transcripts and the history are.
    pub paths: Paths,
    /// The user id that must own the state directory.
    pub uid: u32,
    /// The `date` program, for the local time zone; the closure that runs it is made in the
    /// thread, as a `DateFn` is not `Send`.
    pub date: Option<PathBuf>,
    /// How often to look and report.
    pub timing: Timing,
}

/// A running worker as the drawing thread holds it.
pub struct Feed {
    snapshots: Receiver<Snapshot>,
    /// Dropped to stop the thread: its sleep is a wait on this channel.
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Feed {
    /// The newest snapshot that has arrived since the last call, if any.
    pub fn latest(&self) -> Option<Snapshot> {
        self.snapshots.try_iter().last()
    }

    /// Stops the thread and waits for the pass it is in, at most a chunk, to end.
    pub fn finish(&mut self) {
        self.stop = None;
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }

    /// A feed with no thread behind it, and the sender to give it snapshots.
    #[cfg(test)]
    pub fn from_sender() -> (Sender<Snapshot>, Feed) {
        let (send, snapshots) = channel();
        let feed = Feed {
            snapshots,
            stop: None,
            thread: None,
        };
        (send, feed)
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.finish();
    }
}

impl Worker {
    /// A worker with the default timing.
    pub fn new(paths: Paths, uid: u32, date: Option<PathBuf>) -> Worker {
        Worker {
            paths,
            uid,
            date,
            timing: Timing::DEFAULT,
        }
    }

    /// Starts the thread and returns at once. It reads, saves under the lock, and sends a
    /// snapshot when the totals or the progress changed, at most every `send_every`. It ends
    /// when the feed is finished or dropped, or the receiver is.
    pub fn start(self) -> Feed {
        let (send, snapshots) = channel();
        let (stop, stopped) = channel();
        let thread = thread::spawn(move || self.run(&stopped, &send));
        Feed {
            snapshots,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    fn run(self, stopped: &Receiver<()>, send: &Sender<Snapshot>) {
        let date = self.date.clone();
        let date = move |args: &[&str]| system_date(date.as_deref(), args);
        let offsets = RefCell::new(Offsets::new());
        // `date` runs once for each instant asked about: the offsets cache holds 16, and a
        // fold asks about every old hour.
        let memo: RefCell<BTreeMap<u64, i32>> = RefCell::new(BTreeMap::new());
        let at_s = Cell::new(0);
        let offset_at = |s: u64| {
            let mut memo = memo.borrow_mut();
            if memo.len() >= MAX_OFFSETS {
                memo.clear();
            }
            *memo
                .entry(s)
                .or_insert_with(|| offsets.borrow_mut().at(s, at_s.get(), &date))
        };
        let mut collector = Collector::new(History::default(), Ledger::default());
        let (mut progress, mut pending, mut sent_at) = (None, false, None::<Instant>);
        loop {
            let now = now_ms();
            at_s.set(now / 1000);
            let settings = self.settings(&collector);
            let budget = Budget {
                bytes: BACKFILL_BYTES,
                until_ms: now + BACKFILL_MS,
            };
            // A failed pass may have counted before it failed to save.
            let pass = collector
                .run(&settings, &budget, now, &offset_at, &now_ms)
                .unwrap_or(Pass {
                    progress: None,
                    changed: true,
                });
            pending |= pass.changed || pass.progress.is_some_and(|p| Some(p) != progress);
            progress = pass.progress.or(progress);
            let due = sent_at.is_none_or(|at| at.elapsed() >= self.timing.send_every);
            if let (true, true, Some(progress)) = (pending, due, progress) {
                let history = collector.history();
                let snapshot = Snapshot {
                    earliest_s: history.earliest_s(&offset_at),
                    history: Arc::new(history.clone()),
                    progress,
                };
                if send.send(snapshot).is_err() {
                    break;
                }
                (pending, sent_at) = (false, Some(Instant::now()));
            }
            let mut nap = match progress {
                Some(Progress::Ready | Progress::NoData) => self.timing.idle_nap,
                _ => self.timing.backfill_nap,
            };
            if let (true, Some(at)) = (pending, sent_at) {
                nap = nap.min(self.timing.send_every.saturating_sub(at.elapsed()));
            }
            if stopped.recv_timeout(nap) != Err(RecvTimeoutError::Timeout) {
                break;
            }
        }
        // Saves held back for spacing are made now. A failure has nowhere to go: the next
        // start reads the transcripts again.
        collector.flush(&self.settings(&collector), now_ms()).ok();
    }

    fn settings(&self, collector: &Collector) -> Settings<'_> {
        let every = if collector.history().backfill_done {
            self.timing.save_live
        } else {
            self.timing.save_backfill
        };
        Settings {
            paths: &self.paths,
            uid: self.uid,
            lock_wait_ms: LOCK_WAIT_MS,
            save_every_ms: u64::try_from(every.as_millis()).unwrap_or(u64::MAX),
        }
    }
}

#[cfg(test)]
mod tests;
