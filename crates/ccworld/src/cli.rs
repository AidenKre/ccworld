//! Parses command-line arguments into a `Command`.
//!
//! Must not know: rendering.

mod bench;
mod keeper;
mod profile;
mod telemetry;
mod tokens;
pub use keeper::{KeeperHook, keeper_hook};
pub use tokens::TokensWindow;

pub use crate::bench::live::LiveShape;
use crate::bench::scenario::Matrix;
pub use crate::bench::schedule::Schedule;
pub use crate::profile::Select;

/// What the command line asked ccworld to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Show the fleet view (the default).
    Run {
        /// Write a debug log (`--debug`); `CCWORLD_DEBUG` can ask for one too.
        debug: bool,
        /// Sample CPU, memory and frame time (`--profile`); `CCWORLD_PROFILE` can ask too.
        profile: bool,
    },
    /// Print where the debug log is kept and its newest file.
    DebugPath,
    /// Print the last lines of the debug log.
    DebugTail {
        /// How many lines.
        lines: u32,
    },
    /// Record one Claude hook event from standard input.
    Hook,
    /// Run one of the keeper's hooks on a payload from standard input.
    KeeperHook(KeeperHook),
    /// Print the status line, wrapping the original status line command if given.
    Statusline {
        /// The command that was configured before ccworld, if any.
        original: Option<String>,
    },
    /// Install or remove ccworld's entries in Claude's settings.
    Setup {
        /// Undo a previous install.
        remove: bool,
        /// Skip the confirmation question.
        yes: bool,
    },
    /// Print the live sessions and their state as JSON.
    Status,
    /// Print the saved plan usage as JSON.
    Usage,
    /// Print the saved token totals per session over a window as JSON.
    Tokens(TokensWindow),
    /// Receive Claude Code's OpenTelemetry log events on this port of 127.0.0.1.
    TelemetryServe(u16),
    /// Measure frame cost.
    Bench {
        /// How many ticks of frames to draw.
        frames: u32,
        /// How often frames are drawn.
        schedule: Schedule,
        /// Seconds of live measurement, if requested.
        live_secs: Option<u32>,
        /// The sessions of the live measurement.
        shape: LiveShape,
        /// Fail on a broken budget.
        check: bool,
        /// Which scenarios of the matrix to measure.
        matrix: Matrix,
        /// Print one JSON object instead of text.
        json: bool,
    },
    /// Print what the stored profile runs add up to.
    ProfileReport {
        /// Which runs to read.
        select: Select,
        /// Print one JSON object instead of text.
        json: bool,
    },
    /// Delete the stored profile runs, after asking.
    ProfileClear {
        /// Skip the question.
        yes: bool,
    },
    /// Print the version.
    Version,
    /// Print the usage text.
    Help,
}

/// One line per command, plain words, at most 100 columns each.
pub const USAGE: &str = "\
usage: ccworld [command]
  ccworld, ccworld run          show the fleet of Claude sessions
  ccworld [run] --debug         the same, writing a debug log (CCWORLD_DEBUG=1 or trace does too)
  ccworld [run] --profile       the same, sampling CPU and memory (CCWORLD_PROFILE=1 does too)
  ccworld profile report [--last N | --since 7d] [--json]   what the stored profile runs add up to
  ccworld profile clear [--yes]   delete the stored profile runs, after asking
  ccworld debug path            print where the debug log is kept and its newest file
  ccworld debug tail [N]        print the last N lines of the debug log (N 1-10000, default 50)
  ccworld hook                  record a Claude hook event read from standard input
  ccworld keeper-hook WHICH     run a keeper hook: approval DIR, status DIR or sent
  ccworld statusline [-- CMD]   print the status line, running CMD first if given
  ccworld setup [--remove] [--yes]   add (or with --remove, take out) ccworld's settings
  ccworld status --json         print the live sessions and their state as JSON
  ccworld usage --json          print the saved plan usage as JSON (resets_at in epoch seconds)
  ccworld tokens --json WHEN    token totals as JSON; --range R|--since S [--until U]|--plan-window
  ccworld telemetry serve [--port N]   file Claude Code's OpenTelemetry requests (N 1-65535, 4318)
  ccworld bench [--frames N] [--live SECS [--sessions N] [--busy]] [--fps 5|10] [--check] [--json]
                [--all | --quick | --snow | --scenario NAME] [--size COLSxROWS]
                                measure frame cost (N 1-10000, SECS 1-3600)
  ccworld --version, -V         print the version
  ccworld help, -h, --help      print this text";

/// Turns the arguments (without the program name) into a `Command`.
/// The error is a plain reason, ready to show beside the usage text.
pub fn parse(args: &[String]) -> Result<Command, String> {
    let Some((first, rest)) = args.split_first() else {
        return Ok(Command::Run {
            debug: false,
            profile: false,
        });
    };
    match first.as_str() {
        "run" | "--debug" | "--profile" => parse_run(args),
        "debug" => parse_debug(rest),
        "profile" => profile::parse_profile(rest),
        "hook" => no_more(rest, "hook").map(|()| Command::Hook),
        "--version" | "-V" => no_more(rest, "--version").map(|()| Command::Version),
        "help" | "-h" | "--help" => no_more(rest, "help").map(|()| Command::Help),
        "statusline" => parse_statusline(rest),
        "setup" => parse_setup(rest),
        "status" => json_only(rest, "status", Command::Status),
        "usage" => json_only(rest, "usage", Command::Usage),
        "telemetry" => telemetry::parse_telemetry(rest).map(Command::TelemetryServe),
        "tokens" => tokens::parse_tokens(rest).map(Command::Tokens),
        "bench" => bench::parse_bench(rest),
        other => Err(format!("unknown command '{other}'")),
    }
}

/// `run`, `--debug` and `--profile`, each once and in any order: the fleet view, with a debug
/// log and a profile if asked.
fn parse_run(args: &[String]) -> Result<Command, String> {
    let (mut run, mut debug, mut profile) = (false, false, false);
    for arg in args {
        let seen = match arg.as_str() {
            "run" => &mut run,
            "--debug" => &mut debug,
            "--profile" => &mut profile,
            other => return Err(format!("unknown argument '{other}' for '{}'", args[0])),
        };
        if std::mem::replace(seen, true) {
            return Err(format!("'{arg}' given twice"));
        }
    }
    Ok(Command::Run { debug, profile })
}

/// `debug path`, or `debug tail` with how many lines.
fn parse_debug(rest: &[String]) -> Result<Command, String> {
    match rest {
        [word] if word == "path" => Ok(Command::DebugPath),
        [word] if word == "tail" => Ok(Command::DebugTail { lines: 50 }),
        [word, count] if word == "tail" => {
            number(Some(count), "debug tail", 10_000).map(|lines| Command::DebugTail { lines })
        }
        [] => Err("'debug' needs 'path' or 'tail'".to_string()),
        [word, ..] if word == "path" || word == "tail" => {
            let extra = &rest[1 + usize::from(word == "tail")];
            Err(format!("unknown argument '{extra}' for 'debug {word}'"))
        }
        [other, ..] => Err(format!("unknown argument '{other}' for 'debug'")),
    }
}

/// Fails when arguments follow a command that takes none.
fn no_more(rest: &[String], name: &str) -> Result<(), String> {
    match rest.first() {
        None => Ok(()),
        Some(extra) => Err(format!("'{name}' takes no argument, got '{extra}'")),
    }
}

/// Everything after `--` is the original command; several words are joined by single spaces.
fn parse_statusline(rest: &[String]) -> Result<Command, String> {
    match rest.split_first() {
        None => Ok(Command::Statusline { original: None }),
        Some((sep, words)) if sep == "--" => Ok(Command::Statusline {
            original: if words.is_empty() {
                None
            } else {
                Some(words.join(" "))
            },
        }),
        Some((extra, _)) => Err(format!("unknown argument '{extra}' for 'statusline'")),
    }
}

/// Reads `--remove` and `--yes` in any order.
fn parse_setup(rest: &[String]) -> Result<Command, String> {
    let (mut remove, mut yes) = (false, false);
    for arg in rest {
        match arg.as_str() {
            "--remove" => remove = true,
            "--yes" => yes = true,
            other => return Err(format!("unknown argument '{other}' for 'setup'")),
        }
    }
    Ok(Command::Setup { remove, yes })
}

/// `status` and `usage` take `--json` and nothing else: it is the only form there is.
fn json_only(rest: &[String], name: &str, command: Command) -> Result<Command, String> {
    match rest.split_first() {
        Some((flag, more)) if flag == "--json" => {
            no_more(more, &format!("{name} --json")).map(|()| command)
        }
        Some((extra, _)) => Err(format!("unknown argument '{extra}' for '{name}'")),
        None => Err(format!("'{name}' needs --json")),
    }
}

/// Parses a flag's value as a whole number in `1..=max`.
fn number(value: Option<&String>, flag: &str, max: u32) -> Result<u32, String> {
    let text = value.ok_or_else(|| format!("{flag} needs a number"))?;
    match text.parse::<u32>() {
        Ok(n) if (1..=max).contains(&n) => Ok(n),
        _ => Err(format!(
            "{flag} needs a whole number from 1 to {max}, got '{text}'"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, KeeperHook, LiveShape, Matrix, Schedule, USAGE, keeper_hook, parse};
    use std::path::PathBuf;

    fn p(args: &[&str]) -> Result<Command, String> {
        let owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
        parse(&owned)
    }

    fn sl(original: Option<&str>) -> Command {
        let original = original.map(str::to_string);
        Command::Statusline { original }
    }

    #[test]
    fn run_forms() {
        let plain = Ok(Command::Run {
            debug: false,
            profile: false,
        });
        assert_eq!(p(&[]), plain);
        assert_eq!(p(&["run"]), plain);
        assert!(p(&["run", "x"]).is_err());
        assert_eq!(p(&["hook"]), Ok(Command::Hook));
    }

    #[test]
    fn the_debug_flag_goes_with_the_default_run_and_with_run() {
        let debug = Ok(Command::Run {
            debug: true,
            profile: false,
        });
        assert_eq!(p(&["--debug"]), debug);
        assert_eq!(p(&["--debug", "run"]), debug);
        assert_eq!(p(&["run", "--debug"]), debug);
        assert!(p(&["--debug", "x"]).unwrap_err().contains('x'));
        assert!(p(&["--debug", "run", "x"]).is_err());
        assert!(p(&["run", "--debug", "x"]).is_err());
        assert!(p(&["run", "--other"]).unwrap_err().contains("--other"));
        assert!(p(&["hook", "--debug"]).is_err());
    }

    #[test]
    fn the_profile_flag_goes_with_run_and_with_the_debug_flag_in_any_order() {
        let both = |debug, profile| Ok(Command::Run { debug, profile });
        assert_eq!(p(&["--profile"]), both(false, true));
        assert_eq!(p(&["--profile", "run"]), both(false, true));
        assert_eq!(p(&["run", "--profile"]), both(false, true));
        assert_eq!(p(&["--debug", "--profile"]), both(true, true));
        assert_eq!(p(&["--profile", "--debug"]), both(true, true));
        assert_eq!(p(&["run", "--profile", "--debug"]), both(true, true));
        assert_eq!(p(&["--debug", "run", "--profile"]), both(true, true));
        assert!(p(&["--profile", "x"]).unwrap_err().contains('x'));
        assert!(
            p(&["--profile", "--profile"])
                .unwrap_err()
                .contains("twice")
        );
        assert!(p(&["run", "run"]).unwrap_err().contains("twice"));
        assert!(p(&["--debug", "--debug"]).is_err());
        assert!(p(&["hook", "--profile"]).is_err());
        assert!(p(&["status", "--profile"]).is_err());
    }

    #[test]
    fn debug_path_and_tail() {
        let tail = |lines| Ok(Command::DebugTail { lines });
        assert_eq!(p(&["debug", "path"]), Ok(Command::DebugPath));
        assert_eq!(p(&["debug", "tail"]), tail(50));
        assert_eq!(p(&["debug", "tail", "1"]), tail(1));
        assert_eq!(p(&["debug", "tail", "10000"]), tail(10_000));
        for bad in [
            &["debug"][..],
            &["debug", "other"],
            &["debug", "path", "x"],
            &["debug", "tail", "0"],
            &["debug", "tail", "10001"],
            &["debug", "tail", "x"],
            &["debug", "tail", "5", "6"],
        ] {
            assert!(p(bad).is_err(), "{bad:?}");
        }
        assert!(
            p(&["debug", "tail", "0"])
                .unwrap_err()
                .contains("debug tail")
        );
        assert!(p(&["debug"]).unwrap_err().contains("path"));
        assert!(p(&["debug", "other"]).unwrap_err().contains("other"));
    }

    #[test]
    fn keeper_hook_names_its_three_hooks_and_nothing_else() {
        let k = |args: &[&str]| {
            let owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
            keeper_hook(&owned)
        };
        let directory = PathBuf::from("/work/keeper");
        assert_eq!(
            k(&["approval", "/work/keeper"]),
            KeeperHook::Approval { directory }
        );
        assert_eq!(k(&["status"]), KeeperHook::Status { directory: None });
        assert_eq!(
            k(&["status", "/work/keeper"]),
            KeeperHook::Status {
                directory: Some(PathBuf::from("/work/keeper"))
            }
        );
        assert_eq!(k(&["sent"]), KeeperHook::Sent);
        for bad in [
            &[][..],
            &["approval"],
            &["approval", "/a", "/b"],
            &["status", "x", "y"],
            &["sent", "x"],
            &["other"],
            &["other", "/a"],
        ] {
            assert_eq!(k(bad), KeeperHook::Unknown, "{bad:?}");
        }
    }

    #[test]
    fn statusline_original_is_joined_after_double_dash() {
        assert_eq!(p(&["statusline"]), Ok(sl(None)));
        assert_eq!(p(&["statusline", "--", "a | b"]), Ok(sl(Some("a | b"))));
        assert_eq!(p(&["statusline", "--", "a", "b"]), Ok(sl(Some("a b"))));
        assert_eq!(p(&["statusline", "--"]), Ok(sl(None)));
        assert!(p(&["statusline", "x"]).unwrap_err().contains('x'));
    }

    #[test]
    fn setup_flags_in_any_order() {
        let setup = |remove, yes| Ok(Command::Setup { remove, yes });
        assert_eq!(p(&["setup"]), setup(false, false));
        assert_eq!(p(&["setup", "--remove"]), setup(true, false));
        assert_eq!(p(&["setup", "--yes"]), setup(false, true));
        assert_eq!(p(&["setup", "--yes", "--remove"]), setup(true, true));
        assert_eq!(p(&["setup", "--remove", "--yes"]), setup(true, true));
        assert!(p(&["setup", "--x"]).unwrap_err().contains("--x"));
    }

    #[test]
    fn status_needs_json_and_takes_nothing_else() {
        assert_eq!(p(&["status", "--json"]), Ok(Command::Status));
        assert!(p(&["status"]).unwrap_err().contains("--json"));
        assert!(p(&["status", "--yaml"]).unwrap_err().contains("--yaml"));
        assert!(
            p(&["status", "--json", "extra"])
                .unwrap_err()
                .contains("extra")
        );
    }

    #[test]
    fn usage_needs_json_and_takes_nothing_else() {
        assert_eq!(p(&["usage", "--json"]), Ok(Command::Usage));
        assert!(p(&["usage"]).unwrap_err().contains("--json"));
        assert!(p(&["usage", "--yaml"]).unwrap_err().contains("--yaml"));
        assert!(
            p(&["usage", "--json", "extra"])
                .unwrap_err()
                .contains("extra")
        );
    }

    #[test]
    fn bench_frames_and_live() {
        let with = |frames, live_secs, check| {
            Ok(Command::Bench {
                frames,
                schedule: Schedule::Fps5,
                live_secs,
                shape: LiveShape::default(),
                check,
                matrix: Matrix::Standard,
                json: false,
            })
        };
        let bench = |frames, live_secs| with(frames, live_secs, false);
        assert_eq!(p(&["bench", "--check"]), with(100, None, true));
        assert_eq!(p(&["bench"]), bench(100, None));
        assert_eq!(p(&["bench", "--frames", "1"]), bench(1, None));
        assert_eq!(p(&["bench", "--frames", "10000"]), bench(10_000, None));
        assert_eq!(p(&["bench", "--live", "60"]), bench(100, Some(60)));
        assert_eq!(p(&["bench", "--live", "3600"]), bench(100, Some(3600)));
        assert_eq!(
            p(&["bench", "--live", "1", "--frames", "5"]),
            bench(5, Some(1))
        );
    }

    #[test]
    fn bench_rejects_bad_values() {
        for bad in [
            &["bench", "--frames", "0"][..],
            &["bench", "--frames", "10001"],
            &["bench", "--frames", "x"],
            &["bench", "--frames", "-1"],
            &["bench", "--frames"],
            &["bench", "--live", "0"],
            &["bench", "--live", "3601"],
            &["bench", "--live"],
            &["bench", "--nope"],
        ] {
            assert!(p(bad).is_err(), "{bad:?}");
        }
        assert!(
            p(&["bench", "--frames", "0"])
                .unwrap_err()
                .contains("--frames")
        );
    }

    #[test]
    fn version_and_help() {
        for v in ["--version", "-V"] {
            assert_eq!(p(&[v]), Ok(Command::Version));
        }
        for h in ["help", "-h", "--help"] {
            assert_eq!(p(&[h]), Ok(Command::Help));
        }
        assert!(p(&["--version", "x"]).is_err());
        assert!(p(&["help", "x"]).is_err());
    }

    #[test]
    fn unknown_and_extra_arguments_fail() {
        assert!(p(&["bogus"]).unwrap_err().contains("bogus"));
        assert!(p(&["hook", "extra"]).unwrap_err().contains("extra"));
    }

    #[test]
    fn usage_names_every_command_within_100_columns() {
        for word in [
            "run",
            "--debug",
            "--profile",
            "debug path",
            "debug tail",
            "hook",
            "keeper-hook",
            "statusline",
            "setup",
            "status --json",
            "usage --json",
            "telemetry serve",
            "bench",
            "--version",
            "help",
        ] {
            assert!(USAGE.contains(word), "{word}");
        }
        assert!(USAGE.lines().all(|l| l.chars().count() <= 100));
    }
}
