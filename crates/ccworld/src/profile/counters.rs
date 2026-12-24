//! The numbers the frame loop hands the sampler: relaxed atomics, so recording a frame is a
//! few adds and never waits for the sampler.
//!
//! Must not know: files, processes, or what a phase is called.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use ccworld_term::PresentStats;

use super::hist::{BUCKETS, bucket};
use super::writes::{WriteCounters, WriteTimes};

/// Timed parts of a tick.
pub const PHASES: usize = 4;

/// What the person's workflow looks like at the end of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Context {
    /// Ships on the map.
    pub ships: u64,
    /// Whether the keeper's session is up.
    pub keeper: bool,
    /// Window columns.
    pub cols: u64,
    /// Window rows.
    pub rows: u64,
    /// 1 when the window holds the picture, 0 when it is too small to draw it.
    pub zoom: u64,
    /// Ships that are working.
    pub working: u64,
    /// Ships waiting for the person: blocked for any reason (a permission, a question, a plan,
    /// or an unstated one), or done with a turn the person has not looked at. Anchored,
    /// limited and failed ships are not counted.
    pub waiting: u64,
}

/// Everything recorded since the last `take`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Interval {
    /// Frames drawn.
    pub frames: u64,
    /// Bytes the terminal was sent.
    pub bytes: u64,
    /// Cells drawn again.
    pub cells: u64,
    /// Microseconds spent in each phase, all frames added up.
    pub phase_sum: [u64; PHASES],
    /// The longest each phase took in one frame, in microseconds.
    pub phase_max: [u64; PHASES],
    /// The longest whole frame, in microseconds.
    pub frame_max: u64,
    /// Whole frames by bucket of microseconds, as `hist::bucket` counts them.
    pub frame_buckets: Vec<(usize, u64)>,
    /// The workflow as of the last frame.
    pub context: Context,
    /// Ticks that drew nothing because the picture was out of sight.
    pub hidden_ticks: u64,
    /// Whether the token table is open.
    pub token_table: bool,
    /// Whether the token worker is busy.
    pub token_worker_busy: bool,
    /// The writes to the terminal, in no frame's time.
    pub writes: WriteTimes,
}

/// The shared counters. The frame loop writes, the sampler takes.
pub struct Counters {
    /// Frames since the last take.
    frames: AtomicU64,
    /// Bytes since the last take.
    bytes: AtomicU64,
    /// Cells drawn again since the last take.
    cells: AtomicU64,
    /// Time in each phase since the last take.
    phase_sum: [AtomicU64; PHASES],
    /// The longest each phase took since the last take.
    phase_max: [AtomicU64; PHASES],
    /// The longest frame since the last take.
    frame_max: AtomicU64,
    /// Frames by bucket of their total time since the last take.
    frame_buckets: Vec<AtomicU64>,
    /// Ticks since the last take that composed and presented nothing, the picture being hidden
    /// or the terminal not reading.
    hidden_ticks: AtomicU64,
    /// Ships on the map.
    ships: AtomicU64,
    /// The keeper is up.
    keeper: AtomicBool,
    /// Window columns.
    cols: AtomicU64,
    /// Window rows.
    rows: AtomicU64,
    /// 1 when the window holds the picture, 0 when not.
    zoom: AtomicU64,
    /// Working ships.
    working: AtomicU64,
    /// Ships waiting for the person, as [`Context::waiting`] counts them.
    waiting: AtomicU64,
    /// The token table is open.
    token_table: AtomicBool,
    /// The token worker is busy.
    token_worker_busy: AtomicBool,
    /// The writes to the terminal.
    writes: WriteCounters,
}

impl Default for Counters {
    fn default() -> Counters {
        Counters::new()
    }
}

impl Counters {
    /// Counters with everything at zero.
    pub fn new() -> Counters {
        Counters {
            frames: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            cells: AtomicU64::new(0),
            phase_sum: std::array::from_fn(|_| AtomicU64::new(0)),
            phase_max: std::array::from_fn(|_| AtomicU64::new(0)),
            frame_max: AtomicU64::new(0),
            frame_buckets: (0..BUCKETS).map(|_| AtomicU64::new(0)).collect(),
            hidden_ticks: AtomicU64::new(0),
            ships: AtomicU64::new(0),
            keeper: AtomicBool::new(false),
            cols: AtomicU64::new(0),
            rows: AtomicU64::new(0),
            zoom: AtomicU64::new(0),
            working: AtomicU64::new(0),
            waiting: AtomicU64::new(0),
            token_table: AtomicBool::new(false),
            token_worker_busy: AtomicBool::new(false),
            writes: WriteCounters::new(),
        }
    }

    /// Records one write to the terminal of `us` microseconds. Called on the writer thread.
    pub fn record_write(&self, us: u64) {
        self.writes.record(us);
    }

    /// Records one frame: the microseconds each phase took, what was handed to the terminal,
    /// and the workflow as it stands. The write itself is on another thread and is in no
    /// phase (docs/decisions/0190).
    pub fn record(&self, phases_us: [u64; PHASES], present: PresentStats, context: Context) {
        let relaxed = Ordering::Relaxed;
        self.frames.fetch_add(1, relaxed);
        self.bytes.fetch_add(present.bytes, relaxed);
        self.cells.fetch_add(present.cells, relaxed);
        let mut total = 0u64;
        for (i, us) in phases_us.iter().enumerate() {
            total = total.saturating_add(*us);
            self.phase_sum[i].fetch_add(*us, relaxed);
            self.phase_max[i].fetch_max(*us, relaxed);
        }
        self.frame_max.fetch_max(total, relaxed);
        self.frame_buckets[bucket(total)].fetch_add(1, relaxed);
        self.set_context(context);
    }

    /// Records a tick that drew nothing because the picture was hidden or the terminal was not
    /// reading: the workflow as it stands, and one more hidden tick, but no frame.
    pub fn record_hidden(&self, context: Context) {
        self.hidden_ticks.fetch_add(1, Ordering::Relaxed);
        self.set_context(context);
    }

    /// Records the workflow as it stands without counting a frame.
    fn set_context(&self, context: Context) {
        let relaxed = Ordering::Relaxed;
        self.ships.store(context.ships, relaxed);
        self.keeper.store(context.keeper, relaxed);
        self.cols.store(context.cols, relaxed);
        self.rows.store(context.rows, relaxed);
        self.zoom.store(context.zoom, relaxed);
        self.working.store(context.working, relaxed);
        self.waiting.store(context.waiting, relaxed);
    }

    /// Says whether the token table is open.
    pub fn set_token_table(&self, open: bool) {
        self.token_table.store(open, Ordering::Relaxed);
    }

    /// Says whether the token worker is busy.
    pub fn set_token_worker_busy(&self, busy: bool) {
        self.token_worker_busy.store(busy, Ordering::Relaxed);
    }

    /// Returns what was recorded since the last call and starts over.
    pub fn take(&self) -> Interval {
        let relaxed = Ordering::Relaxed;
        Interval {
            frames: self.frames.swap(0, relaxed),
            bytes: self.bytes.swap(0, relaxed),
            cells: self.cells.swap(0, relaxed),
            phase_sum: std::array::from_fn(|i| self.phase_sum[i].swap(0, relaxed)),
            phase_max: std::array::from_fn(|i| self.phase_max[i].swap(0, relaxed)),
            frame_max: self.frame_max.swap(0, relaxed),
            frame_buckets: self
                .frame_buckets
                .iter()
                .enumerate()
                .map(|(i, n)| (i, n.swap(0, relaxed)))
                .filter(|(_, n)| *n > 0)
                .collect(),
            hidden_ticks: self.hidden_ticks.swap(0, relaxed),
            context: Context {
                ships: self.ships.load(relaxed),
                keeper: self.keeper.load(relaxed),
                cols: self.cols.load(relaxed),
                rows: self.rows.load(relaxed),
                zoom: self.zoom.load(relaxed),
                working: self.working.load(relaxed),
                waiting: self.waiting.load(relaxed),
            },
            token_table: self.token_table.load(relaxed),
            token_worker_busy: self.token_worker_busy.load(relaxed),
            writes: self.writes.take(),
        }
    }

    /// Bytes the counters hold, and the most the [`Interval`] a take hands over can hold, since
    /// the sampler keeps one of those at a time.
    pub fn bytes(&self) -> usize {
        std::mem::size_of::<Counters>()
            + self.frame_buckets.len() * std::mem::size_of::<AtomicU64>()
            + std::mem::size_of::<Interval>()
            + self.frame_buckets.len() * std::mem::size_of::<(usize, u64)>()
            + self.writes.heap_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> Context {
        Context {
            ships: 5,
            keeper: true,
            cols: 272,
            rows: 80,
            zoom: 1,
            working: 3,
            waiting: 1,
        }
    }

    #[test]
    fn a_take_returns_the_sums_and_the_maxima_and_starts_over() {
        let c = Counters::new();
        let wrote = |bytes, cells| PresentStats { bytes, cells };
        c.record([100, 20, 300, 40], wrote(1_000, 10), Context::default());
        c.record([50, 60, 100, 10], wrote(500, 5), context());
        let got = c.take();
        assert_eq!(got.frames, 2);
        assert_eq!((got.bytes, got.cells), (1_500, 15));
        assert_eq!(got.phase_sum, [150, 80, 400, 50]);
        assert_eq!(got.phase_max, [100, 60, 300, 40]);
        assert_eq!(got.frame_max, 460);
        assert_eq!(got.context, context());
        let counted: u64 = got.frame_buckets.iter().map(|(_, n)| n).sum();
        assert_eq!(counted, 2);
        assert!(got.frame_buckets.contains(&(bucket(460), 1)));
        assert!(got.frame_buckets.contains(&(bucket(220), 1)));

        let again = c.take();
        assert_eq!(again.frames, 0);
        assert_eq!((again.bytes, again.cells, again.frame_max), (0, 0, 0));
        assert_eq!(again.phase_sum, [0; PHASES]);
        assert_eq!(again.phase_max, [0; PHASES]);
        assert_eq!(again.frame_buckets, Vec::new());
        // The workflow is a state, not a count: it stays until the next frame says otherwise.
        assert_eq!(again.context, context());
    }

    #[test]
    fn a_hidden_tick_is_counted_apart_from_frames_and_keeps_the_workflow() {
        let c = Counters::new();
        let wrote = |bytes, cells| PresentStats { bytes, cells };
        c.record([10, 10, 10, 10], wrote(100, 1), Context::default());
        assert_eq!(c.take().hidden_ticks, 0);
        c.record_hidden(context());
        c.record_hidden(Context {
            ships: 6,
            ..context()
        });
        c.record([10, 10, 10, 10], wrote(100, 1), context());
        let got = c.take();
        assert_eq!((got.hidden_ticks, got.frames), (2, 1));
        assert_eq!((got.bytes, got.cells), (100, 1));
        assert_eq!(got.context, context());
        c.record_hidden(Context {
            ships: 6,
            ..context()
        });
        let hidden_only = c.take();
        assert_eq!((hidden_only.hidden_ticks, hidden_only.frames), (1, 0));
        assert_eq!(hidden_only.frame_buckets, Vec::new());
        assert_eq!(hidden_only.context.ships, 6);
        assert_eq!(c.take().hidden_ticks, 0);
    }

    #[test]
    fn the_token_flags_are_set_by_name() {
        let c = Counters::new();
        let off = c.take();
        assert!(!off.token_table && !off.token_worker_busy);
        c.set_token_table(true);
        let table = c.take();
        assert!(table.token_table && !table.token_worker_busy);
        c.set_token_worker_busy(true);
        c.set_token_table(false);
        let busy = c.take();
        assert!(!busy.token_table && busy.token_worker_busy);
    }

    #[test]
    fn the_counters_report_their_size() {
        // The counters, their buckets, and the interval a take builds with a pair for each.
        let c = Counters::new();
        let own = std::mem::size_of::<Counters>() + 2 * BUCKETS * 8;
        let interval = std::mem::size_of::<Interval>() + 2 * BUCKETS * 16;
        assert_eq!(c.bytes(), own + interval);
    }
}
