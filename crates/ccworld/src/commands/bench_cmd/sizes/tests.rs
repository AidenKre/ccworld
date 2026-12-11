//! Tests for the run at another window size: what it asks the child and what it takes back.

use std::path::PathBuf;

use super::*;
use crate::bench::figure::write_json;
use crate::bench::live::{LiveReport, LiveShape, write_details};
use crate::cli::{Command, parse};

/// A busy run of 3 sessions for 7 seconds at 408x120.
fn spec() -> LiveSpec {
    LiveSpec {
        secs: 7,
        sessions: 3,
        busy: true,
        size: (408, 120),
        ..LiveSpec::default()
    }
}

#[test]
fn the_child_is_asked_for_exactly_the_run_wanted() {
    for busy in [true, false] {
        let wanted = LiveSpec { busy, ..spec() };
        let Ok(Command::Bench {
            live_secs,
            shape,
            json,
            check,
            ..
        }) = parse(&args(wanted))
        else {
            panic!("the arguments must parse: {:?}", args(wanted));
        };
        assert_eq!((live_secs, json, check), (Some(7), true, false));
        let size = Some((408, 120));
        assert_eq!(
            shape,
            LiveShape {
                sessions: 3,
                busy,
                size
            }
        );
    }
}

#[test]
fn the_memory_and_tick_figures_are_taken_from_what_a_run_prints() {
    let held = crate::bench::gauge::Held {
        mean: 11,
        median: 12,
        p99: 13,
        samples: 7,
    };
    let mut report = LiveReport::default();
    report.used.footprint = Some(held);
    report.used.cpu_x100 = Some(5);
    report.times.ticks_us = vec![100, 300];
    let printed = write_details(&report, &spec(), &mut Vec::new()).unwrap();
    let mut json = Vec::new();
    write_json(&printed, &[], &mut json).unwrap();
    let got = figures_of(&String::from_utf8(json).unwrap(), spec()).unwrap();
    let values: Vec<(&str, u64)> = got.iter().map(|f| (f.key, f.value)).collect();
    assert_eq!(
        values,
        [
            ("footprint_mean", 11),
            ("footprint_median", 12),
            ("footprint_p99", 13),
            ("tick_mean", 200),
            ("tick_p99", 300),
        ]
    );
    for figure in &got {
        assert_eq!(figure.scenario, "live 3 sessions busy 408x120");
        // The ticks are judged against the frame budgets, as in the run itself.
        assert!(printed.contains(figure), "{figure:?}");
    }
    assert_eq!(figures_of("not json", spec()), None);
    assert_eq!(figures_of("{}", spec()), None);
}

/// What a run through `exe` fails with.
fn why(exe: &str) -> String {
    let (mut out, mut err, mut input) = (Vec::new(), Vec::new(), io::empty());
    let mut ctx = Ctx {
        env: std::collections::BTreeMap::new(),
        stdin: &mut input,
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &|| 0,
        exe: PathBuf::from(exe),
        uid: 0,
        stdin_tty: false,
        stdout_tty: false,
        proc_exists: false,
        open: &|_| Err(io::Error::other("open must not be called")),
        end_by_signal: &|_| {},
    };
    run(&mut ctx, spec()).unwrap_err()
}

#[test]
fn a_child_that_cannot_run_fails_or_prints_no_figures_is_an_error() {
    let head = "ccworld: live bench at 408x120 failed: ";
    assert!(why("/nonexistent/ccworld").starts_with(head));
    assert_eq!(
        why("/usr/bin/false"),
        format!("{head}it ended with Some(1)")
    );
    assert_eq!(why("/bin/echo"), format!("{head}it printed no figures"));
}
