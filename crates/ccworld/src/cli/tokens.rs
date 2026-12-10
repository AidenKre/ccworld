//! Parses what follows `tokens`: `--json` and the one window to sum over
//! (docs/decisions/0081).
//!
//! Must not know: the history, the clock, or how a window is checked against either.

use crate::tokens::range::Range;

/// The time `tokens --json` sums over, as the command line gave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokensWindow {
    /// One of the token table's steps (`--range 5h`).
    Range(Range),
    /// From `since` to `until`, in Unix epoch seconds (`--since N [--until N]`); with no
    /// `until`, up to now.
    Between {
        /// Where the window starts.
        since: u64,
        /// Where it ends, if given.
        until: Option<u64>,
    },
    /// The seven days up to the reset of the saved seven-day plan window (`--plan-window`).
    PlanWindow,
}

/// What the flags after `tokens` have set so far.
#[derive(Default)]
struct Seen {
    json: bool,
    range: Option<Range>,
    since: Option<u64>,
    until: Option<u64>,
    plan: bool,
}

/// Reads `--json` and exactly one window from `rest`, each flag at most once and in any
/// order. The error is a plain reason, ready to show beside the usage text.
pub fn parse_tokens(rest: &[String]) -> Result<TokensWindow, String> {
    let mut seen = Seen::default();
    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        let fresh = match arg.as_str() {
            "--json" => !std::mem::replace(&mut seen.json, true),
            "--plan-window" => !std::mem::replace(&mut seen.plan, true),
            "--range" => seen.range.replace(step(it.next())?).is_none(),
            "--since" => seen.since.replace(seconds(it.next(), arg)?).is_none(),
            "--until" => seen.until.replace(seconds(it.next(), arg)?).is_none(),
            other => return Err(format!("unknown argument '{other}' for 'tokens'")),
        };
        if !fresh {
            return Err(format!("'{arg}' given twice"));
        }
    }
    if !seen.json {
        return Err("'tokens' needs --json".to_string());
    }
    match (seen.range, seen.since, seen.until, seen.plan) {
        (Some(range), None, None, false) => Ok(TokensWindow::Range(range)),
        (None, Some(since), until, false) => Ok(TokensWindow::Between { since, until }),
        (None, None, None, true) => Ok(TokensWindow::PlanWindow),
        (None, None, Some(_), false) => Err("--until needs --since".to_string()),
        _ => Err("'tokens' needs exactly one of --range, --since or --plan-window".to_string()),
    }
}

/// A step of the token table, by its label.
fn step(value: Option<&String>) -> Result<Range, String> {
    let text = value.ok_or("--range needs a step such as 5h, 7d or all")?;
    Range::named(text).ok_or_else(|| {
        let all: Vec<&str> = Range::ALL.iter().map(|r| r.label()).collect();
        format!("--range takes one of {}, got '{text}'", all.join(" "))
    })
}

/// A flag's value as Unix epoch seconds.
fn seconds(value: Option<&String>, flag: &str) -> Result<u64, String> {
    let text = value.ok_or_else(|| format!("{flag} needs Unix epoch seconds"))?;
    text.parse()
        .map_err(|_| format!("{flag} needs Unix epoch seconds, got '{text}'"))
}

#[cfg(test)]
mod tests {
    use super::{Range, TokensWindow, parse_tokens};

    fn p(args: &[&str]) -> Result<TokensWindow, String> {
        let owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
        parse_tokens(&owned)
    }

    #[test]
    fn each_window_kind_is_read_in_any_order() {
        let five = Range::named("5h").unwrap();
        assert_eq!(
            p(&["--json", "--range", "5h"]),
            Ok(TokensWindow::Range(five))
        );
        assert_eq!(
            p(&["--range", "5h", "--json"]),
            Ok(TokensWindow::Range(five))
        );
        let between = |since, until| Ok(TokensWindow::Between { since, until });
        assert_eq!(p(&["--json", "--since", "7200"]), between(7200, None));
        assert_eq!(
            p(&["--until", "9000", "--json", "--since", "0"]),
            between(0, Some(9000))
        );
        assert_eq!(
            p(&["--plan-window", "--json"]),
            Ok(TokensWindow::PlanWindow)
        );
    }

    #[test]
    fn json_and_exactly_one_window_are_required() {
        assert_eq!(
            p(&["--range", "5h"]),
            Err("'tokens' needs --json".to_string())
        );
        assert_eq!(p(&[]), Err("'tokens' needs --json".to_string()));
        let one =
            Err("'tokens' needs exactly one of --range, --since or --plan-window".to_string());
        assert_eq!(p(&["--json"]), one);
        assert_eq!(p(&["--json", "--range", "1h", "--plan-window"]), one);
        assert_eq!(p(&["--json", "--range", "1h", "--since", "0"]), one);
        assert_eq!(p(&["--json", "--since", "0", "--plan-window"]), one);
        assert_eq!(p(&["--json", "--range", "1h", "--until", "9"]), one);
        assert_eq!(p(&["--json", "--plan-window", "--until", "9"]), one);
        assert_eq!(
            p(&["--json", "--until", "9"]),
            Err("--until needs --since".to_string())
        );
    }

    #[test]
    fn a_flag_twice_or_an_unknown_one_is_refused() {
        for args in [
            &["--json", "--json", "--plan-window"][..],
            &["--json", "--plan-window", "--plan-window"],
            &["--json", "--range", "1h", "--range", "2h"],
            &["--json", "--since", "0", "--since", "0"],
            &["--json", "--since", "0", "--until", "1", "--until", "2"],
        ] {
            let err = p(args).unwrap_err();
            assert!(err.ends_with("given twice"), "{args:?}: {err}");
        }
        assert_eq!(
            p(&["--json", "--csv"]),
            Err("unknown argument '--csv' for 'tokens'".to_string())
        );
    }

    #[test]
    fn bad_values_are_named() {
        assert_eq!(
            p(&["--json", "--range"]),
            Err("--range needs a step such as 5h, 7d or all".to_string())
        );
        let err = p(&["--json", "--range", "5 hours"]).unwrap_err();
        assert!(err.starts_with("--range takes one of 1h 2h 3h"), "{err}");
        assert!(err.ends_with("12mo all, got '5 hours'"), "{err}");
        assert_eq!(
            p(&["--json", "--since"]),
            Err("--since needs Unix epoch seconds".to_string())
        );
        assert_eq!(
            p(&["--json", "--since", "-1"]),
            Err("--since needs Unix epoch seconds, got '-1'".to_string())
        );
        assert_eq!(
            p(&["--json", "--since", "0", "--until", "soon"]),
            Err("--until needs Unix epoch seconds, got 'soon'".to_string())
        );
    }

    #[test]
    fn the_command_line_reaches_it_and_the_usage_text_names_it() {
        let args: Vec<String> = ["tokens", "--json", "--plan-window"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        assert_eq!(
            crate::cli::parse(&args),
            Ok(crate::cli::Command::Tokens(TokensWindow::PlanWindow))
        );
        let line = crate::cli::USAGE
            .lines()
            .find(|l| l.contains("tokens --json"))
            .unwrap();
        for flag in ["--range", "--since", "--plan-window"] {
            assert!(line.contains(flag), "{flag}");
        }
    }
}
