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
    let asked = Asked {
        plan: Plan {
            frames: 7,
            schedule: Schedule::Fps10,
        },
        live_secs,
        shape: LiveShape::default(),
        check,
        matrix: Matrix::Standard,
        json: false,
    };
    let with = With {
        sections,
        outside_live: &[],
        row: NO_ROW,
        live: FAKE_LIVE,
    };
    run_with(asked, with)
}

/// The exit status, standard output and standard error of the bench as asked.
fn run_with(asked: Asked, with: With) -> (u8, String, String) {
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
    let code = bench_with(&mut ctx, asked, with);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

/// A matrix that measures nothing.
const NO_ROW: Row = |_, _, _| Ok(Vec::new());

const FAKE_LIVE: Live = |_, spec, report, out| {
    LIVE.with(|l| l.borrow_mut().push((spec.secs, report)));
    if report {
        say(out, "live line");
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
    assert_eq!(lines_starting(&out, "not measured").len(), 12);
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

/// A scenario that says its name and is over the bytes budget.
const NAMED_ROW: Row = |scenario, frames, out| {
    writeln!(out, "row {} {frames}", scenario.name())?;
    Ok(vec![Figure::judged(
        &budget::BYTES_PER_FRAME,
        &scenario.name(),
        100_000,
    )])
};

/// The bench over `NAMED_ROW`, a section and the live bench, with the quick set.
fn quick(check: bool, json: bool, live_secs: Option<u32>) -> (u8, String, String) {
    let asked = Asked {
        plan: Plan {
            frames: 7,
            schedule: Schedule::Fps10,
        },
        live_secs,
        shape: LiveShape::default(),
        check,
        matrix: Matrix::Quick,
        json,
    };
    let with = With {
        sections: &[broken],
        outside_live: &[],
        row: NAMED_ROW,
        live: FAKE_LIVE,
    };
    run_with(asked, with)
}

#[test]
fn a_narrowed_run_takes_its_scenarios_and_no_section() {
    let (code, out, err) = quick(false, false, None);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        [
            "row 136x40/basic/open/10fps 7",
            "row 136x40/basic/frozen/10fps 7",
            "row 136x40/full/frozen/10fps 7",
            "row 272x80/basic/open/10fps 7",
            "row 272x80/full/frozen/10fps 7",
            "row 136x40/basic/open/medium/10fps 7",
            "row 136x40/basic/frozen/medium/10fps 7",
        ]
    );
}

#[test]
fn check_judges_the_scenarios() {
    let (code, out, _) = quick(true, false, None);
    assert_eq!(code, 1);
    assert_eq!(lines_starting(&out, "row").len(), 7);
    assert_eq!(lines_starting(&out, "over").len(), 7);
}

#[test]
fn json_is_the_only_output_and_only_check_makes_it_fail() {
    for (check, code, runs) in [(false, 0, 1), (true, 1, 3)] {
        LIVE.with(|l| l.borrow_mut().clear());
        let (got, out, _) = quick(check, true, Some(5));
        assert_eq!(got, code);
        assert_eq!(out.lines().count(), 1, "{out}");
        let json = ccworld_json::parse(&out).unwrap();
        let figures = json.get("figures").unwrap().as_array().unwrap();
        assert_eq!(figures.len(), 8, "7 scenarios and the live bench");
        let live = LIVE.with(|l| l.borrow().clone());
        assert_eq!(live.len(), runs);
        assert_eq!(live[0], (5, false), "the live bench prints nothing");
    }
}

#[test]
fn the_quick_bench_prints_json_with_the_figures_of_its_seven_scenarios() {
    let asked = Asked {
        plan: Plan {
            frames: 1,
            schedule: Schedule::Fps5,
        },
        live_secs: None,
        shape: LiveShape::default(),
        check: false,
        matrix: Matrix::Quick,
        json: true,
    };
    let with = With {
        sections: SECTIONS,
        outside_live: &[],
        row: crate::bench::scenario::run,
        live: FAKE_LIVE,
    };
    let (code, out, err) = run_with(asked, with);
    assert_eq!((code, err.as_str()), (0, ""));
    let json = ccworld_json::parse(&out).unwrap();
    let figures = json.get("figures").unwrap().as_array().unwrap();
    let bytes: Vec<&str> = figures
        .iter()
        .filter(|f| f.get("key").and_then(|v| v.as_str()) == Some("bytes_per_frame"))
        .map(|f| f.get("scenario").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(bytes.len(), 7);
    assert_eq!(bytes[4], "272x80/full/frozen/5fps");
    assert_eq!(bytes[6], "136x40/basic/frozen/medium/10fps");
}

#[test]
fn the_matrix_is_taken_only_when_judged_read_or_chosen() {
    for (check, json, matrix, rows) in [
        (false, false, Matrix::Standard, 0),
        (true, false, Matrix::Standard, 52),
        (false, true, Matrix::Standard, 52),
        (false, false, Matrix::All, 78),
        (false, false, Matrix::Quick, 7),
    ] {
        let asked = Asked {
            plan: Plan {
                frames: 7,
                schedule: Schedule::Fps10,
            },
            live_secs: None,
            shape: LiveShape::default(),
            check,
            matrix,
            json,
        };
        let with = With {
            sections: &[],
            outside_live: &[],
            row: NAMED_ROW,
            live: FAKE_LIVE,
        };
        let (_, out, _) = run_with(asked, with);
        let taken = if json {
            let json = ccworld_json::parse(&out).unwrap();
            json.get("figures").unwrap().as_array().unwrap().len()
        } else {
            lines_starting(&out, "row").len()
        };
        assert_eq!(taken, rows, "{check} {json} {matrix:?}");
    }
}

#[test]
fn only_a_plain_live_bench_leaves_out_the_sections_outside_it() {
    const OUTSIDE: Section = |_, out| {
        writeln!(out, "outside")?;
        Ok(Vec::new())
    };
    for (live_secs, check, taken) in [
        (None, false, true),
        (Some(60), false, false),
        (Some(60), true, true),
    ] {
        let asked = Asked {
            plan: Plan {
                frames: 7,
                schedule: Schedule::Fps10,
            },
            live_secs,
            shape: LiveShape::default(),
            check,
            matrix: Matrix::Standard,
            json: false,
        };
        let with = With {
            sections: &[fine],
            outside_live: &[OUTSIDE],
            row: NO_ROW,
            live: FAKE_LIVE,
        };
        let (_, out, _) = run_with(asked, with);
        assert!(out.starts_with("report of 7\n"), "{out}");
        let outside = !lines_starting(&out, "outside").is_empty();
        assert_eq!(outside, taken, "{live_secs:?} {check}");
    }
}
