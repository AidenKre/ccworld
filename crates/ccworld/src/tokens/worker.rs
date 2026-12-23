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

use self::mirror::Mirror;
use self::slot::{Slot, SlotSender, slot};
use super::ingest::{Budget, Collector, LiveSessions, Pass, Progress, Settings};
use super::{History, Labels, Ledger, OffsetAt};
use crate::claude::tokens_file::ids_file;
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
    /// The sleep between looks at the live sessions' files alone.
    pub live_nap: Duration,
    /// The shortest time between two snapshots.
    pub send_every: Duration,
    /// The shortest time between two saves of the history file while transcripts are read.
    pub save_backfill: Duration,
    /// The shortest time between two saves once they are read.
    pub save_live: Duration,
    /// How long after `date` gave no answer it is asked again.
    pub date_retry: Duration,
}

impl Timing {
    /// 50 ms while reading, 10 s when idle, the live sessions' files every second, a snapshot
    /// at most every 2 s, a save at most every 5 s while reading and every 120 s after
    /// (record 0173), and `date` asked again 30 s after it failed.
    pub const DEFAULT: Timing = Timing {
        backfill_nap: Duration::from_millis(50),
        idle_nap: Duration::from_secs(10),
        live_nap: Duration::from_secs(1),
        send_every: Duration::from_secs(2),
        save_backfill: Duration::from_secs(5),
        save_live: Duration::from_secs(120),
        date_retry: Duration::from_secs(30),
    };
}

impl Timing {
    /// The sleep after a pass that left `progress`, with `failures` passes in a row that could
    /// not run: the lock was busy or something failed. Each doubles the sleep, up to the idle
    /// one, so that a persistent fault is looked at every few seconds and not twenty times a
    /// second.
    pub fn nap(&self, progress: Option<Progress>, failures: u32) -> Duration {
        let base = match progress {
            Some(Progress::Ready | Progress::NoData) => self.idle_nap,
            _ => self.backfill_nap,
        };
        if failures == 0 {
            return base;
        }
        let doubled = self.backfill_nap.saturating_mul(1_u32 << failures.min(16));
        doubled.min(self.idle_nap.max(base))
    }
}

/// How many passes in a row could not run after one more: a failed pass, or one that found the
/// lock busy (no `progress`), adds one, and a pass that read resets the count.
fn failures_after(failures: u32, failed: bool, progress: Option<Progress>) -> u32 {
    if failed || progress.is_none() {
        failures.saturating_add(1)
    } else {
        0
    }
}

/// The snapshot of what `collector` holds now, made by `mirror` from the sessions changed since
/// the last one.
fn snapshot_of(
    collector: &mut Collector,
    mirror: &mut Mirror,
    progress: Progress,
    offset_at: OffsetAt,
) -> Snapshot {
    let touched = collector.take_touched();
    let history = collector.history();
    Snapshot {
        earliest_s: history.earliest_s(offset_at),
        history: mirror.next(history, touched),
        progress,
    }
}

/// How long after the last snapshot the spare copy of the [`Mirror`] is let go: a session that
/// is working sends one every few seconds and keeps it, a quiet one has no use for the room.
const MIRROR_REST: Duration = Duration::from_secs(30);

/// Whether the spare copy of the mirror is let go, `since_send` after the last snapshot.
fn spare_unused(since_send: Option<Duration>) -> bool {
    since_send.is_some_and(|since| since >= MIRROR_REST)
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
    /// The newest snapshot not yet taken.
    snapshots: Slot<Snapshot>,
    /// The live sessions' labels, for the thread to save.
    labels: Sender<Labels>,
    /// Which sessions are live, for the thread to look at their files between passes.
    live: Sender<LiveSessions>,
    /// Dropped to stop the thread: its sleep is a wait on this channel.
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Feed {
    /// The newest snapshot that has arrived since the last call, if any.
    pub fn latest(&self) -> Option<Snapshot> {
        self.snapshots.take()
    }

    /// Gives the thread the labels of the live sessions, by id, to save with their totals at
    /// its next pass ([`super::ingest::Collector::want_labels`]). Sending costs a pass
    /// nothing; the caller sends only when they changed. A thread that has ended drops them.
    pub fn label(&self, labels: Labels) {
        self.labels.send(labels).ok();
    }

    /// Gives the thread the live sessions and their transcripts, whose files it then looks at
    /// every `live_nap` ([`super::ingest::Collector::watch_live`]). The caller sends only when
    /// they changed. A thread that has ended drops them.
    pub fn watch(&self, live: LiveSessions) {
        self.live.send(live).ok();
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
    pub fn from_sender() -> (SlotSender<Snapshot>, Feed) {
        let (send, _labels, feed) = Feed::wired();
        (send, feed)
    }

    /// A feed with no thread behind it, the sender to give it snapshots, and where the labels
    /// it is given arrive.
    #[cfg(test)]
    pub fn wired() -> (SlotSender<Snapshot>, Receiver<Labels>, Feed) {
        let (send, snapshots) = slot();
        let (labels, labelled) = channel();
        let (live, _) = channel();
        let feed = Feed {
            snapshots,
            labels,
            live,
            stop: None,
            thread: None,
        };
        (send, labelled, feed)
    }

    /// A feed with no thread behind it, and where the live sessions it is given arrive.
    #[cfg(test)]
    pub fn watching() -> (Receiver<LiveSessions>, Feed) {
        let (_, mut feed) = Feed::from_sender();
        let (live, watched) = channel();
        feed.live = live;
        (watched, feed)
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
        let (send, snapshots) = slot();
        let (stop, stopped) = channel();
        let (labels, labelled) = channel();
        let (live, watched) = channel();
        let thread = thread::spawn(move || self.run(&stopped, &send, &labelled, &watched));
        Feed {
            snapshots,
            labels,
            live,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    fn run(
        self,
        stopped: &Receiver<()>,
        send: &SlotSender<Snapshot>,
        labelled: &Receiver<Labels>,
        watched: &Receiver<LiveSessions>,
    ) {
        let date = self.date.clone();
        let date = move |args: &[&str]| system_date(date.as_deref(), args);
        let offsets = RefCell::new(Offsets::new());
        // `date` runs once for each instant asked about: the offsets cache holds 16, and a
        // fold asks about every old day. Only answers are kept: an instant `date` failed on
        // is asked about again, after a wait, never settled by a guess.
        let memo: RefCell<BTreeMap<u64, i32>> = RefCell::new(BTreeMap::new());
        let at_s = Cell::new(0);
        let retry_at_ms = Cell::new(0);
        let retry_ms = u64::try_from(self.timing.date_retry.as_millis()).unwrap_or(u64::MAX);
        let try_offset_at = |s: u64| {
            let mut memo = memo.borrow_mut();
            if let Some(&offset) = memo.get(&s) {
                return Some(offset);
            }
            if now_ms() < retry_at_ms.get() {
                return None;
            }
            let Some(offset) = offsets.borrow_mut().try_at(s, &date) else {
                retry_at_ms.set(now_ms().saturating_add(retry_ms));
                return None;
            };
            if memo.len() >= MAX_OFFSETS {
                memo.clear();
            }
            memo.insert(s, offset);
            Some(offset)
        };
        // For the totals' start, which has no use for a failure: the current offset stands in.
        let offset_at = |s: u64| {
            try_offset_at(s).unwrap_or_else(|| offsets.borrow_mut().current(at_s.get(), &date))
        };
        let mut collector = Collector::new(History::default(), Ledger::default());
        // This process stays for hours, and the ids are most of what it would hold.
        collector.ids_outside(ids_file);
        let (mut progress, mut pending, mut sent_at) = (None, false, None::<Instant>);
        let mut failures = 0_u32;
        let mut mirror = Mirror::default();
        // When the next pass over the whole tree is due.
        let mut pass_at = Instant::now();
        loop {
            let now = now_ms();
            at_s.set(now / 1000);
            let settings = self.settings(&collector);
            if let Some(labels) = labelled.try_iter().last() {
                collector.want_labels(labels);
            }
            if let Some(live) = watched.try_iter().last() {
                collector.watch_live(&self.paths.projects_dir(), &live, now);
            }
            let budget = Budget {
                bytes: BACKFILL_BYTES,
                until_ms: now + BACKFILL_MS,
            };
            let whole = Instant::now() >= pass_at;
            let ran = if whole {
                let ran = collector.run(&settings, &budget, now, &try_offset_at, &now_ms);
                ran.map(Some)
            } else if failures == 0 {
                collector.run_live(&settings, &budget, now, &try_offset_at, &now_ms)
            } else {
                // Each pass that reads tries a failed save again, and a live session writes
                // every few seconds: the back-off would be lost.
                Ok(None)
            };
            // A failed pass may have counted before it failed to save, so what it held is
            // shown all the same, unless the reply ids could not be read.
            let failed = ran.is_err();
            let ran = ran.unwrap_or_else(|_| {
                Some(Pass {
                    progress: collector.progress_now(),
                    changed: true,
                })
            });
            if let Some(pass) = ran {
                failures = failures_after(failures, failed, pass.progress);
                pending |= pass.changed || pass.progress.is_some_and(|p| Some(p) != progress);
                progress = pass.progress.or(progress);
                // A look at the live files never puts the next whole pass off, or a session
                // that writes often would starve the others of it. It brings it forward when
                // it could not run, or ran into a budget used up or a history saved by
                // another, after which only a whole pass goes on.
                let next = Instant::now() + self.timing.nap(progress, failures);
                if whole {
                    pass_at = next;
                } else if failures > 0 {
                    pass_at = pass_at.min(next);
                } else if !collector.settled() {
                    pass_at = pass_at.min(Instant::now() + self.timing.backfill_nap);
                }
            }
            let due = sent_at.is_none_or(|at| at.elapsed() >= self.timing.send_every);
            if let (true, true, Some(progress), true) =
                (pending, due, progress, collector.shown().is_some())
            {
                let snapshot = snapshot_of(&mut collector, &mut mirror, progress, &offset_at);
                if send.send(snapshot).is_err() {
                    break;
                }
                (pending, sent_at) = (false, Some(Instant::now()));
            }
            if spare_unused(sent_at.map(|at| at.elapsed())) {
                mirror.rest();
            }
            // Woken this often whether or not a session is live yet, so that one that
            // appears is looked at within it.
            let until_pass = pass_at.saturating_duration_since(Instant::now());
            let mut nap = until_pass.min(self.timing.live_nap);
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
            backfill: true,
        }
    }
}

pub mod mirror;
pub mod slot;
#[cfg(test)]
mod slot_tests;
#[cfg(test)]
mod tests;
