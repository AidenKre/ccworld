//! Tests for `profile report` and `profile clear` arguments: the windows, their ages and the
//! error for both together.

use super::*;

fn p(args: &[&str]) -> Result<Command, String> {
    let owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    super::super::parse(&owned)
}

macro_rules! report {
    ($select:expr, $json:expr) => {
        Ok(Command::ProfileReport {
            select: $select,
            json: $json,
        })
    };
}

#[test]
fn a_report_with_no_window_reads_every_run() {
    assert_eq!(p(&["profile", "report"]), report!(Select::All, false));
    assert_eq!(
        p(&["profile", "report", "--json"]),
        report!(Select::All, true)
    );
}

#[test]
fn last_takes_a_count() {
    assert_eq!(
        p(&["profile", "report", "--last", "5"]),
        report!(Select::Last(5), false)
    );
    assert_eq!(
        p(&["profile", "report", "--json", "--last", "1"]),
        report!(Select::Last(1), true)
    );
    assert_eq!(
        p(&["profile", "report", "--last", "100000"]),
        report!(Select::Last(100_000), false)
    );
    for bad in ["0", "-1", "x", "100001", ""] {
        let err = p(&["profile", "report", "--last", bad]).unwrap_err();
        assert!(err.contains("--last"), "{err}");
    }
    assert!(
        p(&["profile", "report", "--last"])
            .unwrap_err()
            .contains("needs a number")
    );
}

#[test]
fn since_takes_hours_days_or_weeks() {
    let since = |secs| report!(Select::Since(secs), false);
    assert_eq!(
        p(&["profile", "report", "--since", "36h"]),
        since(36 * 3600)
    );
    assert_eq!(
        p(&["profile", "report", "--since", "7d"]),
        since(7 * 86_400)
    );
    assert_eq!(
        p(&["profile", "report", "--since", "2w"]),
        since(2 * 604_800)
    );
    assert_eq!(
        p(&["profile", "report", "--since", "1h", "--json"]),
        report!(Select::Since(3600), true)
    );
}

#[test]
fn an_age_must_be_a_whole_number_with_a_unit() {
    for bad in [
        "7",
        "d",
        "0d",
        "-1d",
        "1.5d",
        "7m",
        "7 d",
        "7D",
        "",
        "99999999999999999999d",
        "18446744073709551615w",
    ] {
        let err = p(&["profile", "report", "--since", bad]).unwrap_err();
        assert!(
            err.contains("--since needs a whole number and h, d or w"),
            "{bad}: {err}"
        );
        assert!(err.contains(&format!("'{bad}'")), "{err}");
    }
    assert!(
        p(&["profile", "report", "--since"])
            .unwrap_err()
            .contains("needs an age")
    );
}

#[test]
fn both_windows_together_are_an_error_in_either_order() {
    let expected = Err("--last and --since cannot be given together".to_string());
    assert_eq!(
        p(&["profile", "report", "--last", "3", "--since", "7d"]),
        expected
    );
    assert_eq!(
        p(&["profile", "report", "--since", "7d", "--last", "3"]),
        expected
    );
}

#[test]
fn a_flag_given_twice_or_an_unknown_one_is_an_error() {
    for twice in ["--json", "--last 1", "--since 1d"] {
        let mut args = vec!["profile", "report"];
        args.extend(twice.split(' '));
        args.extend(twice.split(' '));
        assert!(p(&args).unwrap_err().contains("given twice"), "{twice}");
    }
    let err = p(&["profile", "report", "--all"]).unwrap_err();
    assert!(
        err.contains("'--all'") && err.contains("profile report"),
        "{err}"
    );
}

#[test]
fn clear_takes_only_yes() {
    assert_eq!(
        p(&["profile", "clear"]),
        Ok(Command::ProfileClear { yes: false })
    );
    assert_eq!(
        p(&["profile", "clear", "--yes"]),
        Ok(Command::ProfileClear { yes: true })
    );
    let err = p(&["profile", "clear", "--json"]).unwrap_err();
    assert!(
        err.contains("'--json'") && err.contains("profile clear"),
        "{err}"
    );
}

#[test]
fn profile_alone_or_with_another_word_is_an_error() {
    assert!(p(&["profile"]).unwrap_err().contains("'report' or 'clear'"));
    assert!(p(&["profile", "show"]).unwrap_err().contains("'show'"));
}

#[test]
fn the_usage_names_both_commands() {
    assert!(crate::cli::USAGE.contains("ccworld profile report [--last N | --since 7d] [--json]"));
    assert!(crate::cli::USAGE.contains("ccworld profile clear [--yes]"));
    assert!(
        crate::cli::USAGE.lines().all(|l| l.len() <= 110),
        "usage lines are short"
    );
}
