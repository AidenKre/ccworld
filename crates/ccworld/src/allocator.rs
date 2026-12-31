//! Whether the long-running program starts itself again with macOS's allocator told to save
//! memory, and which variables its children must then not inherit (docs/decisions/0149). The
//! allocator reads its variable only as a process starts.
//!
//! Must not know: how a process is replaced or started, or the real environment.

use crate::cli::{Command, parse};

/// The variable that asks the allocator to save memory.
const SPACE: &str = "MallocSpaceEfficient";
/// Set beside [`SPACE`] when ccworld set it, which also stops a second restart.
const MARK: &str = "CCWORLD_SPACE_EFFICIENT";

/// What the restarted program finds added to its environment.
pub const ADDED: [(&str, &str); 2] = [(SPACE, "1"), (MARK, "1")];

/// Whether to restart: only on macOS, only for the fleet view at a terminal and for the live
/// bench that measures it, and never when the allocator's variable is already set, to any
/// value. `has` says whether a variable is set; `args` are without the program's name.
pub fn restart_wanted(
    macos: bool,
    has: &dyn Fn(&str) -> bool,
    args: &[String],
    stdin_tty: bool,
    stdout_tty: bool,
) -> bool {
    if !macos || has(SPACE) || has(MARK) {
        return false;
    }
    match parse(args) {
        // Without both terminals a run only prints the usage text.
        Ok(Command::Run { .. } | Command::Demo) => stdin_tty && stdout_tty,
        #[cfg(any(test, feature = "dev"))]
        Ok(Command::Bench { live_secs, .. }) => live_secs.is_some(),
        _ => false,
    }
}

/// The variables no child is to inherit: those of [`ADDED`] if ccworld set them, else none,
/// so that a person's own setting reaches their commands.
pub fn not_for_children(has: &dyn Fn(&str) -> bool) -> &'static [&'static str] {
    if has(MARK) { &[SPACE, MARK] } else { &[] }
}

#[cfg(test)]
mod tests {
    use super::{ADDED, not_for_children, restart_wanted};

    const SPACE: &str = "MallocSpaceEfficient";
    const MARK: &str = "CCWORLD_SPACE_EFFICIENT";

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    /// The answer on macOS, at a terminal, with no variable set.
    fn wanted(words: &[&str]) -> bool {
        restart_wanted(true, &|_| false, &args(words), true, true)
    }

    #[test]
    fn the_fleet_view_restarts_with_or_without_its_flags() {
        for words in [
            &[][..],
            &["run"],
            &["--debug"],
            &["--profile"],
            &["run", "--debug", "--profile"],
            &["demo"],
        ] {
            assert!(wanted(words), "{words:?}");
        }
    }

    #[test]
    fn the_live_bench_restarts_and_the_other_benches_do_not() {
        assert!(wanted(&["bench", "--live", "40"]));
        assert!(wanted(&[
            "bench", "--json", "--live", "1", "--size", "680x200"
        ]));
        assert!(!wanted(&["bench"]));
        assert!(!wanted(&["bench", "--frames", "5"]));
        assert!(!wanted(&["bench", "--check"]));
    }

    #[test]
    fn the_live_bench_needs_no_terminal() {
        let words = args(&["bench", "--live", "40"]);
        assert!(restart_wanted(true, &|_| false, &words, false, false));
    }

    #[test]
    fn a_short_command_or_a_bad_one_never_restarts() {
        for words in [
            &["hook"][..],
            &["keeper-hook", "sent"],
            &["statusline"],
            &["statusline", "--", "run"],
            &["setup"],
            &["status", "--json"],
            &["usage", "--json"],
            &["debug", "path"],
            &["--version"],
            &["help"],
            &["run", "extra"],
            &["bogus"],
        ] {
            assert!(!wanted(words), "{words:?}");
        }
    }

    #[test]
    fn a_run_without_both_terminals_does_not_restart() {
        for (stdin_tty, stdout_tty) in [(false, true), (true, false), (false, false)] {
            let answer = restart_wanted(true, &|_| false, &[], stdin_tty, stdout_tty);
            assert!(!answer, "{stdin_tty} {stdout_tty}");
        }
    }

    #[test]
    fn nothing_restarts_off_macos() {
        assert!(!restart_wanted(false, &|_| false, &[], true, true));
    }

    #[test]
    fn a_setting_already_there_or_the_mark_of_a_restart_stops_it() {
        for set in [SPACE, MARK] {
            let has = |name: &str| name == set;
            assert!(!restart_wanted(true, &has, &[], true, true), "{set}");
        }
    }

    #[test]
    fn a_restarted_program_does_not_restart_again() {
        let has = |name: &str| ADDED.iter().any(|&(added, _)| added == name);
        assert!(!restart_wanted(true, &has, &[], true, true));
        assert_eq!(ADDED, [(SPACE, "1"), (MARK, "1")]);
    }

    #[test]
    fn children_lose_the_variables_only_when_ccworld_set_them() {
        assert_eq!(not_for_children(&|name| name == MARK), [SPACE, MARK]);
        assert_eq!(not_for_children(&|name| name == SPACE), [""; 0]);
        assert_eq!(not_for_children(&|_| false), [""; 0]);
    }
}
