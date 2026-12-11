//! Optional marks around the jobs a tick runs: each job's time in each tick, and the time of
//! the whole tick, for whoever asked for them. A mark that was not set reads no clock.
//!
//! Must not know: what the jobs do, or how the times are reported.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A job of one tick, in the order reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// Reading the session directory.
    SessionFiles,
    /// Reading the event files.
    Events,
    /// Asking which session processes are alive.
    Liveness,
    /// Following the transcripts.
    Transcripts,
    /// Usage, hooks flag, points and pruning.
    Slow,
    /// Taking the keeper's answer.
    Keeper,
    /// Token counts, their labels and the usage table.
    Tokens,
    /// Looking for a hand edit of the settings.
    Settings,
    /// Asking which windows have focus.
    Focus,
}

/// Every job, in the order of [`Job`].
pub const JOBS: [Job; 9] = [
    Job::SessionFiles,
    Job::Events,
    Job::Liveness,
    Job::Transcripts,
    Job::Slow,
    Job::Keeper,
    Job::Tokens,
    Job::Settings,
    Job::Focus,
];

impl Job {
    /// What reports call the job.
    pub fn name(self) -> &'static str {
        match self {
            Job::SessionFiles => "session files",
            Job::Events => "events",
            Job::Liveness => "liveness probe",
            Job::Transcripts => "transcripts",
            Job::Slow => "slow jobs",
            Job::Keeper => "keeper",
            Job::Tokens => "tokens",
            Job::Settings => "settings",
            Job::Focus => "focus",
        }
    }
}

/// One job over the ticks recorded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Microseconds in all ticks together.
    pub sum_us: u64,
    /// The most microseconds in one tick.
    pub max_us: u64,
    /// Ticks the job ran in.
    pub ran: u64,
}

/// What was recorded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Times {
    /// Each job, indexed as [`JOBS`].
    pub jobs: [Tally; JOBS.len()],
    /// Microseconds of each whole tick, in order.
    pub ticks_us: Vec<u64>,
}

/// What the clones of one [`Marks`] share.
struct Shared {
    /// Microseconds since some fixed moment.
    clock: Box<dyn Fn() -> u64>,
    /// Each job's time in the tick now running; `None` while it has not run.
    now: [Cell<Option<u64>>; JOBS.len()],
    /// The ticks already closed.
    done: RefCell<Times>,
}

/// A recorder of job times. Clones record into the same place.
#[derive(Clone)]
pub struct Marks(Rc<Shared>);

impl Marks {
    /// A recorder that reads `clock`, which gives microseconds.
    pub fn new(clock: Box<dyn Fn() -> u64>) -> Marks {
        Marks(Rc::new(Shared {
            clock,
            now: std::array::from_fn(|_| Cell::new(None)),
            done: RefCell::default(),
        }))
    }

    /// Closes the tick, which took `whole_us` in all: what its jobs took joins their tallies.
    pub fn end_tick(&self, whole_us: u64) {
        let mut done = self.0.done.borrow_mut();
        done.ticks_us.push(whole_us);
        for (tally, now) in done.jobs.iter_mut().zip(&self.0.now) {
            if let Some(us) = now.take() {
                tally.sum_us += us;
                tally.max_us = tally.max_us.max(us);
                tally.ran += 1;
            }
        }
    }

    /// The ticks closed so far.
    pub fn times(&self) -> Times {
        self.0.done.borrow().clone()
    }
}

/// A job being timed; its time is recorded when this is dropped.
pub struct Running {
    /// Where the time goes.
    marks: Marks,
    /// The job.
    job: Job,
    /// The clock when it began.
    from: u64,
}

impl Drop for Running {
    fn drop(&mut self) {
        let shared = &self.marks.0;
        let spent = (shared.clock)().saturating_sub(self.from);
        let now = &shared.now[self.job as usize];
        now.set(Some(now.get().unwrap_or(0) + spent));
    }
}

/// Starts timing `job` until the answer is dropped; nothing when no marks are set.
#[must_use]
pub fn mark(marks: Option<&Marks>, job: Job) -> Option<Running> {
    marks.map(|marks| Running {
        from: (marks.0.clock)(),
        marks: marks.clone(),
        job,
    })
}

#[cfg(test)]
mod tests;
