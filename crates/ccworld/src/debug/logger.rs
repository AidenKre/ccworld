//! The logger: lines go into a bounded queue and a thread of its own writes them, so the frame
//! loop never waits on the disk. A line that finds the queue full is dropped and counted.
//!
//! Must not know: what the lines say, or any other part of the app.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::Level;
use super::files::Rotating;
use super::line::{Entry, Value, build};

/// The writer thread's name, so a panic hook can tell it from the others.
pub const WRITER_THREAD: &str = "ccworld-debug";
/// The most bytes in one file.
pub const MAX_FILE_BYTES: u64 = 8 << 20;
/// How many files are kept.
pub const KEEP_FILES: usize = 5;
/// How many lines may wait for the writer.
pub const QUEUE_LINES: usize = 4096;
/// How long the writer sits idle before it pushes what it has to the disk.
const IDLE_FLUSH: Duration = Duration::from_millis(500);
/// How many times, and how far apart, a request that must not be lost tries a full queue.
const DELIVER_TRIES: u32 = 100;
/// The pause between those tries.
const DELIVER_PAUSE: Duration = Duration::from_millis(5);
/// The longest a flush waits for the writer to answer.
const FLUSH_WAIT: Duration = Duration::from_secs(2);

/// Where and how a log is written.
#[derive(Clone, Debug)]
pub struct Settings {
    /// The directory for the files; it must exist and be private.
    pub dir: PathBuf,
    /// The noisiest level written.
    pub level: Level,
    /// Unix seconds when the run began, for the file names.
    pub started_s: u64,
    /// The home directory, written as `~` wherever it appears.
    pub home: String,
    /// The most bytes in one file.
    pub max_bytes: u64,
    /// How many files are kept.
    pub keep: usize,
    /// How many lines may wait for the writer.
    pub queue: usize,
}

impl Settings {
    /// The usual limits: 8 MiB a file, the newest 5 files, 4096 queued lines.
    pub fn new(dir: PathBuf, level: Level, started_s: u64, home: String) -> Settings {
        Settings {
            dir,
            level,
            started_s,
            home,
            max_bytes: MAX_FILE_BYTES,
            keep: KEEP_FILES,
            queue: QUEUE_LINES,
        }
    }
}

/// What the writer is asked to do.
pub enum Msg {
    /// Write this line.
    Line(String),
    /// Push everything written so far to the disk, then answer.
    Flush(SyncSender<()>),
    /// Push everything to the disk and end.
    Stop,
}

/// The way to the writer: a bounded queue and the count of lines that did not fit.
pub struct Queue {
    /// The sending end.
    tx: SyncSender<Msg>,
    /// Lines lost: dropped for want of room, or that the disk refused.
    dropped: Arc<AtomicU64>,
    /// Nanoseconds the writer has spent working, waiting for input not counted.
    busy_ns: Arc<AtomicU64>,
}

impl Queue {
    /// A queue of `capacity` messages, and the end the writer reads.
    pub fn new(capacity: usize) -> (Queue, Receiver<Msg>) {
        let (tx, rx) = mpsc::sync_channel(capacity);
        let dropped = Arc::new(AtomicU64::new(0));
        let busy_ns = Arc::new(AtomicU64::new(0));
        (
            Queue {
                tx,
                dropped,
                busy_ns,
            },
            rx,
        )
    }

    /// Queues `line` without waiting; a full queue drops it and counts it.
    pub fn offer(&self, line: String) {
        if self.tx.try_send(Msg::Line(line)).is_err() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Queues `line` like [`Queue::deliver`] does, and counts it as lost if it did not get in.
    pub fn offer_urgent(&self, line: String) {
        if !self.deliver(Msg::Line(line)) {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Queues a request that must not be lost, trying a full queue for about half a second.
    /// False when it did not get in.
    pub fn deliver(&self, mut msg: Msg) -> bool {
        for _ in 0..DELIVER_TRIES {
            match self.tx.try_send(msg) {
                Ok(()) => return true,
                Err(TrySendError::Disconnected(_)) => return false,
                Err(TrySendError::Full(back)) => {
                    msg = back;
                    thread::sleep(DELIVER_PAUSE);
                }
            }
        }
        false
    }

    /// How many lines have been lost so far.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// The counters the writer adds to: lines the disk refused, and its busy nanoseconds.
    pub fn counters(&self) -> Counters {
        Counters {
            lost: Arc::clone(&self.dropped),
            busy_ns: Arc::clone(&self.busy_ns),
        }
    }
}

/// What the writer counts about itself.
pub struct Counters {
    /// Lines the disk refused.
    pub lost: Arc<AtomicU64>,
    /// Nanoseconds spent working, so the profiler can take the log's own cost out of what it
    /// measures.
    pub busy_ns: Arc<AtomicU64>,
}

/// Writes what arrives on `rx` into `files` until told to stop or until every sender is gone.
/// The files are flushed when the queue has been quiet for half a second.
pub fn write_all(rx: &Receiver<Msg>, mut files: Rotating, counters: &Counters) {
    let lost = &counters.lost;
    let refused = |result: io::Result<()>| {
        if result.is_err() {
            lost.fetch_add(1, Ordering::Relaxed);
        }
    };
    loop {
        let received = rx.recv_timeout(IDLE_FLUSH);
        let began = Instant::now();
        let done = match received {
            Ok(Msg::Line(line)) => {
                refused(files.write_line(&line));
                false
            }
            Ok(Msg::Flush(answer)) => {
                refused(files.flush());
                // The asker may have given up waiting.
                answer.send(()).ok();
                false
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                refused(files.flush());
                false
            }
            Ok(Msg::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                refused(files.flush());
                true
            }
        };
        let spent = u64::try_from(began.elapsed().as_nanos()).unwrap_or(u64::MAX);
        counters.busy_ns.fetch_add(spent, Ordering::Relaxed);
        if done {
            return;
        }
    }
}

/// A running log: the queue, the writer thread and what is needed to make lines.
pub struct Logger {
    /// The way to the writer.
    queue: Queue,
    /// The noisiest level written.
    level: Level,
    /// When the run began, for `t_ms`.
    started: Instant,
    /// The home directory, written as `~`.
    home: String,
    /// The writer thread until the log is shut down.
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Logger {
    /// Opens the first file and starts the writer thread.
    pub fn start(settings: &Settings) -> io::Result<Logger> {
        let files = Rotating::open(
            &settings.dir,
            settings.started_s,
            settings.max_bytes,
            settings.keep,
        )?;
        let (queue, rx) = Queue::new(settings.queue);
        let counters = queue.counters();
        let worker = thread::Builder::new()
            .name(WRITER_THREAD.to_string())
            .spawn(move || write_all(&rx, files, &counters))?;
        Ok(Logger::assemble(
            queue,
            worker,
            settings.level,
            settings.home.clone(),
        ))
    }

    /// A logger over a queue and the thread that reads it.
    fn assemble(queue: Queue, worker: JoinHandle<()>, level: Level, home: String) -> Logger {
        Logger {
            queue,
            level,
            started: Instant::now(),
            home,
            worker: Mutex::new(Some(worker)),
        }
    }

    /// The noisiest level this log writes.
    pub fn level(&self) -> Level {
        self.level
    }

    /// Writes an event now, if its level is wanted.
    pub fn log(&self, level: Level, area: &str, event: &str, fields: Vec<(String, Value)>) {
        let elapsed = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.log_at(elapsed, level, area, event, fields);
    }

    /// Writes an event that happened `t_ms` milliseconds into the run, if its level is wanted.
    pub fn log_at(
        &self,
        t_ms: u64,
        level: Level,
        area: &str,
        event: &str,
        fields: Vec<(String, Value)>,
    ) {
        if level > self.level {
            return;
        }
        let entry = Entry {
            t_ms,
            level,
            area,
            event,
            fields,
        };
        self.queue.offer(build(entry, &self.home));
    }

    /// Writes an event that must not be lost to a busy queue, as the last event of a run must
    /// not: it waits for room for about half a second, and counts the line as lost only if
    /// none came.
    pub fn log_urgent(&self, level: Level, area: &str, event: &str, fields: Vec<(String, Value)>) {
        if level > self.level {
            return;
        }
        let entry = Entry {
            t_ms: u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX),
            level,
            area,
            event,
            fields,
        };
        self.queue.offer_urgent(build(entry, &self.home));
    }

    /// How many lines have been lost so far.
    pub fn dropped(&self) -> u64 {
        self.queue.dropped()
    }

    /// Nanoseconds the writer thread has spent working so far, not counting the time it waited
    /// for lines. The profiler subtracts it from the process's own figures.
    pub fn busy_ns(&self) -> u64 {
        self.queue.busy_ns.load(Ordering::Relaxed)
    }

    /// Waits, for a short while, until everything logged so far is on the disk.
    pub fn flush(&self) {
        let (answer, wait) = mpsc::sync_channel(1);
        if self.queue.deliver(Msg::Flush(answer)) {
            // A writer that does not answer in time is not worth hanging the caller for.
            wait.recv_timeout(FLUSH_WAIT).ok();
        }
    }

    /// Whether the writer is still running.
    pub fn is_running(&self) -> bool {
        self.worker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Writes the count of lost lines if it is not zero, then ends the writer once everything
    /// is on the disk. Safe to call again.
    pub fn shutdown(&self) {
        let Some(worker) = self
            .worker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        else {
            return;
        };
        let lost = self.queue.dropped();
        if lost > 0 {
            let entry = Entry {
                t_ms: u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX),
                level: Level::Warn,
                area: "debug",
                event: "dropped",
                fields: vec![("count".to_string(), Value::from(lost))],
            };
            self.queue.deliver(Msg::Line(build(entry, &self.home)));
        }
        // Every sender of the queue is still alive here (this logger's and a panic hook's), so a
        // writer that was never told to stop would be waited on for ever.
        if self.queue.deliver(Msg::Stop) {
            // A writer that panicked has nothing more to say.
            worker.join().ok();
        }
    }
}

#[cfg(test)]
mod tests;
