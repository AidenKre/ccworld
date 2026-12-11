//! Tests for `bench --check` over made-up sections and a made-up live bench: nothing here
//! measures anything.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;

use ccworld_term::{OpenArgs, Terminal};

use super::*;
use crate::bench::budget;
use crate::bench::schedule::Schedule;

thread_local! {
    /// How often the counting section ran, and what the live bench was asked.
    static RUNS: RefCell<u64> = const { RefCell::new(0) };
    static LIVE: RefCell<Vec<(u32, bool)>> = const { RefCell::new(Vec::new()) };
}

fn no_terminal(_: &OpenArgs) -> io::Result<Box<dyn Terminal>> {
    Err(io::Error::other("open must not be called"))
}

/// The exit status, standard output and standard error of the bench over `sections`.
fn run(check: bool, live_secs: Option<u32>, sections: &[Section]) -> (u8, String, String) {
    let (mut out, mut err, mut input) = (Vec::new(), Vec::new(), io::empty());
    let mut ctx = Ctx {
        env: BTreeMap::new(),
        stdin: &mut input,
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &|| 0,
        exe: PathBuf::from("/opt/bin/ccworld"),
        uid: 0,
        stdin_tty: false,
        stdout_tty: false,
        proc_exists: false,
        open: &no_terminal,
        end_by_signal: &|_| {},
    };
    let asked = Asked {
        plan: Plan {
            frames: 7,
            schedule: Schedule::Fps10,
        },
        live_secs,
        check,
    };
    let code = bench_with(&mut ctx, asked, sections, FAKE_LIVE);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

const FAKE_LIVE: Live = |ctx, secs, report| {
    LIVE.with(|l| l.borrow_mut().push((secs, report)));
    if report {
        say(ctx.stdout, "live line");
    }
    // The further runs are faster.
    let ms = if report { 600 } else { 400 };
    Ok(vec![Figure::judged(&budget::FIRST_FRAME, "live", ms)])
};

fn fine(plan: Plan, out: &mut dyn Write) -> io::Result<Vec<Figure>> {
    let Plan { frames, schedule } = plan;
    assert_eq!(schedule, Schedule::Fps10, "the sections get what was asked");
    writeln!(out, "report of {frames}")?;
    Ok(vec![
        Figure::judged(&budget::FRAME_MEAN, "a", 1),
        Figure::recorded(
            "frames",
            "a",
            u64::from(frames),
            crate::bench::figure::Unit::Count,
        ),
    ])
}

const TOO_MANY_BYTES: Section =
    |_, _| Ok(vec![Figure::judged(&budget::BYTES_PER_FRAME, "b", 100_000)]);

/// Slow, then fast, then slow again.
const COUNTING: Section = |_, _| {
    let run = RUNS.with(|r| {
        *r.borrow_mut() += 1;
        *r.borrow()
    });
    let us = if run == 2 { 2_000 } else { 9_000 };
    Ok(vec![Figure::judged(&budget::FRAME_MEAN, "c", us)])
};

fn broken(_: Plan, _: &mut dyn Write) -> io::Result<Vec<Figure>> {
    Err(io::Error::other("no clock"))
}

fn lines_starting<'a>(text: &'a str, word: &str) -> Vec<&'a str> {
    text.lines().filter(|l| l.starts_with(word)).collect()
}

#[test]
fn check_with_every_figure_inside_exits_0_after_the_report() {
    let (code, out, err) = run(true, None, &[fine]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(
        out.starts_with(
            "report of 7\nok · frame_mean · a · 1 us · under 3000 us\n\
         recorded · frames · a · 7 · no limit\nnot measured · frame_p99"
        ),
        "{out}"
    );
    assert_eq!(out.matches("report of 7").count(), 1);
    assert_eq!(lines_starting(&out, "not measured").len(), 8);
}

#[test]
fn one_figure_over_its_budget_exits_1_with_one_over_line() {
    let (code, out, _) = run(true, None, &[fine, TOO_MANY_BYTES]);
    assert_eq!(code, 1);
    assert_eq!(
        lines_starting(&out, "over"),
        ["over · bytes_per_frame · b · 100000 B · under 100000 B"]
    );
}

#[test]
fn without_check_only_the_report_is_written_and_the_exit_is_0() {
    let (code, out, _) = run(false, None, &[fine, TOO_MANY_BYTES]);
    assert_eq!((code, out.as_str()), (0, "report of 7\n"));
}

#[test]
fn a_time_is_judged_by_the_smallest_of_3_runs() {
    let (code, out, _) = run(true, None, &[COUNTING]);
    assert_eq!(RUNS.with(|r| *r.borrow()), 3);
    assert_eq!(code, 0);
    assert!(out.starts_with("ok · frame_mean · c · 2000 us"), "{out}");
}

#[test]
fn check_runs_the_live_bench_3_times_and_prints_one() {
    let (code, out, _) = run(true, Some(60), &[fine]);
    assert_eq!(
        LIVE.with(|l| l.borrow().clone()),
        [(60, true), (1, false), (1, false)]
    );
    assert_eq!(out.matches("live line").count(), 1);
    assert_eq!(code, 0);
    assert!(out.contains("ok · first_frame · live · 400 ms · at most 500 ms"));
}

#[test]
fn without_check_the_live_bench_runs_once() {
    let (code, out, _) = run(false, Some(5), &[fine]);
    assert_eq!(LIVE.with(|l| l.borrow().clone()), [(5, true)]);
    assert_eq!((code, out.as_str()), (0, "report of 7\nlive line\n"));
}

#[test]
fn a_section_that_fails_exits_1_and_says_why() {
    let (code, out, err) = run(true, None, &[broken]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert_eq!(err, "ccworld: bench failed: no clock\n");
}
