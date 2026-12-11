//! Tests for the job marks, over a made-up clock and made-up ticks: nothing here waits.

use super::*;
use crate::app::sources::Sources;
use crate::bench::live::{LiveSpec, NullTerminal, app_of, build_state, paths_of};
use crate::testutil::TempDir;

/// A clock that gives what `at` holds.
fn clock_of(at: &Rc<Cell<u64>>) -> Box<dyn Fn() -> u64> {
    let at = at.clone();
    Box::new(move || at.get())
}

#[test]
fn a_jobs_times_add_up_in_a_tick_and_one_that_did_not_run_counts_zero() {
    let at = Rc::new(Cell::new(0));
    let marks = Marks::new(clock_of(&at));
    let run = |job, us: u64| {
        let running = mark(Some(&marks), job);
        at.set(at.get() + us);
        drop(running);
    };
    run(Job::Events, 3);
    run(Job::Events, 4);
    run(Job::Focus, 2);
    marks.end_tick(20);
    run(Job::Events, 5);
    marks.end_tick(30);
    marks.end_tick(1);
    let times = marks.times();
    assert_eq!(times.ticks_us, [20, 30, 1]);
    let tally = |job: Job| times.jobs[job as usize];
    let of = |sum_us, max_us, ran| Tally {
        sum_us,
        max_us,
        ran,
    };
    assert_eq!(tally(Job::Events), of(12, 7, 2));
    assert_eq!(tally(Job::Focus), of(2, 2, 1));
    assert_eq!(tally(Job::Keeper), of(0, 0, 0));
}

#[test]
fn without_marks_nothing_is_timed() {
    assert!(mark(None, Job::Events).is_none());
}

#[test]
fn the_jobs_are_in_the_order_of_their_names() {
    for (i, job) in JOBS.into_iter().enumerate() {
        assert_eq!(job as usize, i);
    }
    let names = JOBS.map(Job::name).join(",");
    assert_eq!(
        names,
        "session files,events,liveness probe,transcripts,slow jobs,keeper,tokens,settings,focus"
    );
}

#[test]
fn each_job_of_a_tick_is_marked_only_when_it_runs() {
    let dir = TempDir::new("marks-tick");
    let spec = LiveSpec {
        secs: 1,
        sessions: 2,
        transcript_bytes: 2048,
        busy: false,
        ..LiveSpec::default()
    };
    let started = 1_700_000_000_000;
    build_state(dir.path(), &spec, started).unwrap();
    let paths = paths_of(dir.path());
    let at = Rc::new(Cell::new(0));
    // Each look at the clock is one microsecond later, so every run of a job takes 1.
    let counting = {
        let at = at.clone();
        Box::new(move || {
            at.set(at.get() + 1);
            at.get()
        })
    };
    let marks = Marks::new(counting);
    let mut app = app_of(&paths, started);
    app.mark_jobs(marks.clone());
    let probe =
        Box::new(move |pids: &[u32], _| Some(pids.iter().map(|&p| (p, started / 1000)).collect()));
    let slow = crate::app::slow::Slow::new(paths.clone(), 0);
    let mut sources = Sources::new(paths, probe, false, slow);
    sources.mark_jobs(marks.clone());
    let mut term = NullTerminal::new(136, 40);
    // 27 ticks of 200 ms, to 5.2 s: the files are due every fifth tick.
    for tick in 0..27 {
        app.tick(&mut sources, &mut term, started + tick * 200)
            .unwrap();
    }
    let times = marks.times();
    assert_eq!(times.ticks_us.len(), 27);
    let ran = JOBS.map(|job| times.jobs[job as usize].ran);
    // The probe runs at the start only, being 10 s apart; the slow jobs again at 5 s, which
    // is when the settings are first looked at again.
    assert_eq!(ran, [6, 27, 1, 6, 2, 27, 27, 1, 27]);
    // One microsecond a run; the first tick runs two slow jobs, the usual ones and the prune.
    let took = JOBS.map(|job| times.jobs[job as usize].sum_us);
    assert_eq!(took, [6, 27, 1, 6, 3, 27, 27, 1, 27]);
    assert!(times.ticks_us.iter().any(|&us| us > 0));
}
