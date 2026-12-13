//! What only a dev build offers, the profiler and the bench, and what a build without them says
//! when asked for either (docs/decisions/0139).
//!
//! Must not know: what the profiler or the bench do.

/// Whether this build has the profiler and the bench. Unit tests compile both whatever the
/// features are, so they count as a build that has them.
pub(super) const DEV: bool = cfg!(any(test, feature = "dev"));

/// Why `asked` is refused, and how to install a ccworld that has it.
pub(super) fn refusal(asked: &str) -> String {
    format!(
        "'{asked}' is only in a dev build of ccworld; reinstall with \
         `cargo install --path crates/ccworld --locked --features dev`"
    )
}

#[cfg(test)]
mod tests {
    use super::super::{Command, parse_in};

    fn p(args: &[&str], dev: bool) -> Result<Command, String> {
        parse_in(
            &args.iter().map(ToString::to_string).collect::<Vec<_>>(),
            dev,
        )
    }

    #[test]
    fn a_build_without_them_refuses_the_profiler_and_the_bench_and_says_how_to_get_them() {
        for (args, asked) in [
            (&["--profile"][..], "--profile"),
            (&["run", "--profile"], "--profile"),
            (&["--debug", "--profile"], "--profile"),
            (&["profile", "report"], "profile"),
            (&["profile"], "profile"),
            (&["bench"], "bench"),
            (&["bench", "--frames", "0"], "bench"),
        ] {
            let want = format!(
                "'{asked}' is only in a dev build of ccworld; reinstall with `cargo install \
                 --path crates/ccworld --locked --features dev`"
            );
            assert_eq!(p(args, false), Err(want), "{args:?}");
        }
    }

    #[test]
    fn a_dev_build_takes_them() {
        assert_eq!(
            p(&["--profile"], true),
            Ok(Command::Run {
                debug: false,
                profile: true
            })
        );
        assert!(matches!(
            p(&["profile", "report"], true),
            Ok(Command::ProfileReport { .. })
        ));
        assert!(matches!(p(&["bench"], true), Ok(Command::Bench { .. })));
    }

    #[test]
    fn a_build_without_them_still_runs_and_still_debugs() {
        let run = |debug| {
            Ok(Command::Run {
                debug,
                profile: false,
            })
        };
        assert_eq!(p(&[], false), run(false));
        assert_eq!(p(&["run"], false), run(false));
        assert_eq!(p(&["--debug"], false), run(true));
        assert_eq!(p(&["help"], false), Ok(Command::Help));
    }
}
