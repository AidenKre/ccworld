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
        size: NO_SIZE,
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

/// A size run that measures nothing.
const NO_SIZE: SizeRun = |_, _| Ok(Vec::new());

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
    let table: String = [
        "136x40",
        "204x60",
        "272x80",
        "408x120",
        "680x200",
        "4000x1000",
    ]
    .map(|size| format!("live size {size} · footprint not measured · tick time not measured\n"))
    .concat();
    assert_eq!((code, out), (0, format!("report of 7\nlive line\n{table}")));
}

thread_local! {
    /// The window sizes the size run was asked for.
    static SIZES_RUN: RefCell<Vec<(u16, u16)>> = const { RefCell::new(Vec::new()) };
}

/// A size run whose footprint is the window's columns and whose p99 tick is over its budget
/// at 408 columns.
const FAKE_SIZE: SizeRun = |_, spec| {
    SIZES_RUN.with(|s| s.borrow_mut().push(spec.size));
    let scenario = crate::bench::live::scenario_of(&spec);
    let cols = u64::from(spec.size.0);
    let tick = if cols == 408 { 20_000 } else { 5 };
    let of = |key, budget: &budget::Budget, value| Figure {
        key,
        ..Figure::judged(budget, &scenario, value)
    };
    Ok(vec![
        of("footprint_mean", &budget::FOOTPRINT_MEAN, cols),
        of("footprint_median", &budget::FOOTPRINT_MEDIAN, cols + 1),
        of("footprint_p99", &budget::FOOTPRINT_P99, cols + 2),
        of("tick_mean", &budget::FRAME_MEAN, 4),
        of("tick_p99", &budget::FRAME_P99, tick),
    ])
};

/// The live bench with `--all` or without, judged or as JSON, with the made-up size run.
fn live_sizes(matrix: Matrix, check: bool, json: bool) -> (u8, String, Vec<(u16, u16)>) {
    SIZES_RUN.with(|s| s.borrow_mut().clear());
    let asked = Asked {
        plan: Plan {
            frames: 7,
            schedule: Schedule::Fps10,
        },
        live_secs: Some(60),
        shape: LiveShape::default(),
        check,
        matrix,
        json,
    };
    let with = With {
        sections: &[],
        outside_live: &[],
        row: NO_ROW,
        live: FAKE_LIVE,
        size: FAKE_SIZE,
    };
    let (code, out, _) = run_with(asked, with);
    (code, out, SIZES_RUN.with(|s| s.borrow().clone()))
}

#[test]
fn all_runs_the_live_bench_once_at_every_other_size_and_judges_them() {
    let (code, out, sizes) = live_sizes(Matrix::All, true, false);
    // Once each, though `--check` measures three times; 272x80 is the run of this process.
    assert_eq!(
        sizes,
        [(136, 40), (204, 60), (408, 120), (680, 200), (4000, 1000)]
    );
    assert!(out.contains(
        "live size 136x40 · footprint mean 136 B · median 137 B · p99 138 B · tick mean 4 us · p99 5 us\n"
    ), "{out}");
    assert!(
        out.contains("live size 272x80 · footprint not measured"),
        "{out}"
    );
    assert!(
        out.contains("over · tick_p99 · live 20 sessions 408x120 · 20000 us"),
        "{out}"
    );
    assert_eq!(code, 1);
}

#[test]
fn without_all_no_other_size_is_run_and_json_names_the_ones_not_measured() {
    let (code, out, sizes) = live_sizes(Matrix::Standard, false, true);
    assert_eq!((code, sizes), (0, Vec::new()));
    let json = ccworld_json::parse(&out).unwrap();
    let missing = json.get("sizes_not_measured").unwrap().as_array().unwrap();
    assert_eq!(missing.len(), 6);
    assert_eq!(missing[0].as_str(), Some("136x40"));
    let (_, out, _) = live_sizes(Matrix::All, false, true);
    let json = ccworld_json::parse(&out).unwrap();
    let missing = json.get("sizes_not_measured").unwrap().as_array().unwrap();
    // Only the made-up live bench at 272x80 gives no memory.
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].as_str(), Some("272x80"));
}

#[test]
fn one_size_is_a_live_run_and_nothing_else() {
    let asked = Asked {
        plan: Plan {
            frames: 7,
            schedule: Schedule::Fps10,
        },
        live_secs: Some(5),
        shape: LiveShape {
            size: Some((136, 40)),
            ..LiveShape::default()
        },
        check: false,
        matrix: Matrix::Standard,
        json: false,
    };
    let with = With {
        sections: &[fine],
        outside_live: &[fine],
        row: NO_ROW,
        live: FAKE_LIVE,
        size: FAKE_SIZE,
    };
    let (code, out, _) = run_with(asked, with);
    assert_eq!(code, 0);
    assert!(out.starts_with("live line\nlive size 136x40 · "), "{out}");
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
        size: NO_SIZE,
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
            "row 136x40/basic/open/10fps 7",
            "row 136x40/basic/frozen/10fps 7",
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
        // One small scenario is painted, so that a real figure still reaches the JSON.
        row: |scenario, frames, out| match scenario.name().as_str() {
            "136x40/basic/frozen/10fps" => crate::bench::scenario::run(scenario, frames, out),
            _ => NAMED_ROW(scenario, frames, out),
        },
        live: FAKE_LIVE,
        size: NO_SIZE,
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
    assert_eq!(bytes[6], "136x40/basic/frozen/10fps");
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
            size: NO_SIZE,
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
            size: NO_SIZE,
        };
        let (_, out, _) = run_with(asked, with);
        assert!(out.starts_with("report of 7\n"), "{out}");
        let outside = !lines_starting(&out, "outside").is_empty();
        assert_eq!(outside, taken, "{live_secs:?} {check}");
    }
}
