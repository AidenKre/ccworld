//! Which terminal ccworld is in, as far as the environment says: whether it is kitty, and
//! whether it can be expected to draw octants. Read from variables alone, so that start-up
//! waits for no answer (docs/decisions/0210).
//!
//! Must not know: escape sequences, sessions.

use std::collections::BTreeMap;

use crate::rc::NO_REMOTE;

/// The variable that says which characters to draw pictures with: `octants` or `quadrants`.
pub const BLOCKS_VAR: &str = "CCWORLD_BLOCKS";

/// `TERM_PROGRAM` of terminals that are not kitty but may have inherited its variables, having
/// been started from a kitty window. tmux is not one: it draws through the terminal around it.
const NOT_KITTY: [&str; 5] = [
    "Apple_Terminal",
    "iTerm.app",
    "WezTerm",
    "ghostty",
    "vscode",
];

/// Why window switching does not work in a terminal that is not kitty and has no socket of one.
pub const NO_SWITCHING: &str =
    "this terminal cannot switch windows: Enter shows where the session runs";

/// What starts the answer to a switch there; [`place`] gives what follows.
const RUNS: &str = "no window switching here: ";

/// The words for a switch that cannot be made to a session on the terminal `tty`, or with no
/// `tty` known, of the process `pid`.
#[must_use]
pub fn runs_on(tty: Option<&str>, pid: u32) -> String {
    match tty {
        Some(tty) => format!("{RUNS}on {tty}"),
        None => format!("{RUNS}as pid {pid}"),
    }
}

/// Where the session runs, such as `on ttys004`, when `why` came from [`runs_on`].
#[must_use]
pub fn place(why: &str) -> Option<&str> {
    why.strip_prefix(RUNS)
}

/// The variables of `env` to open the terminal with when it must not be reached by remote
/// control: `PATH`, to find `stty`, those [`Host::of`] reads, without which kitty would be
/// taken for another terminal, and [`NO_REMOTE`] in place of whatever named a socket.
#[must_use]
pub fn without_remote(env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let told = [
        "PATH",
        "TERM",
        "TERM_PROGRAM",
        "KITTY_WINDOW_ID",
        BLOCKS_VAR,
    ];
    let kept = told.iter().filter_map(|name| env.get_key_value(*name));
    let off = (NO_REMOTE.0.to_string(), NO_REMOTE.1.to_string());
    kept.map(|(name, value)| (name.clone(), value.clone()))
        .chain([off])
        .collect()
}

/// What the environment says about the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Host {
    /// Kitty, or tmux or a shell inside it.
    pub kitty: bool,
    /// Pictures are drawn with octants (U+1CD00 and up); else with quadrants.
    pub octants: bool,
}

impl Host {
    /// The host `env` describes. It is kitty with `TERM=xterm-kitty`, or with
    /// `KITTY_WINDOW_ID` and no other terminal's `TERM_PROGRAM`. Octants are expected of kitty
    /// and Ghostty, which draw them without a font; `CCWORLD_BLOCKS` overrides, and any other
    /// value of it is passed over.
    pub fn of(env: &BTreeMap<String, String>) -> Host {
        let get = |name: &str| env.get(name).map(String::as_str);
        let (term, program) = (get("TERM"), get("TERM_PROGRAM"));
        let kitty = term == Some("xterm-kitty")
            || (env.contains_key("KITTY_WINDOW_ID")
                && !program.is_some_and(|p| NOT_KITTY.contains(&p)));
        let ghostty = term == Some("xterm-ghostty") || program == Some("ghostty");
        let octants = match get(BLOCKS_VAR) {
            Some("octants") => true,
            Some("quadrants") => false,
            _ => kitty || ghostty,
        };
        Host { kitty, octants }
    }
}

#[cfg(test)]
mod tests {
    use super::{Host, NO_REMOTE, place, runs_on, without_remote};
    use std::collections::BTreeMap;

    fn host(pairs: &[(&str, &str)]) -> (bool, bool) {
        let env: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        let host = Host::of(&env);
        (host.kitty, host.octants)
    }

    #[test]
    fn kitty_is_told_by_its_term_or_its_window_id() {
        assert_eq!(host(&[("TERM", "xterm-kitty")]), (true, true));
        assert_eq!(host(&[("KITTY_WINDOW_ID", "3")]), (true, true));
        let tmux = [("KITTY_WINDOW_ID", "3"), ("TERM_PROGRAM", "tmux")];
        assert_eq!(host(&tmux), (true, true));
    }

    #[test]
    fn a_terminal_started_from_kitty_is_not_kitty() {
        for program in ["Apple_Terminal", "iTerm.app", "WezTerm", "vscode"] {
            let env = [("KITTY_WINDOW_ID", "3"), ("TERM_PROGRAM", program)];
            assert_eq!(host(&env), (false, false), "{program}");
        }
    }

    #[test]
    fn ghostty_draws_octants_without_being_kitty() {
        assert_eq!(host(&[("TERM", "xterm-ghostty")]), (false, true));
        let inherited = [("KITTY_WINDOW_ID", "3"), ("TERM_PROGRAM", "ghostty")];
        assert_eq!(host(&inherited), (false, true));
    }

    #[test]
    fn an_unknown_terminal_gets_quadrants() {
        assert_eq!(host(&[]), (false, false));
        assert_eq!(host(&[("TERM", "xterm-256color")]), (false, false));
    }

    #[test]
    fn without_remote_control_only_the_kind_of_terminal_and_the_path_are_told() {
        let pairs = |list: &[(&str, &str)]| -> BTreeMap<String, String> {
            list.iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect()
        };
        let kept = [
            ("PATH", "/bin"),
            ("TERM", "xterm-kitty"),
            ("TERM_PROGRAM", "tmux"),
            ("KITTY_WINDOW_ID", "3"),
            ("CCWORLD_BLOCKS", "octants"),
        ];
        let dropped = [
            ("HOME", "/h"),
            ("TMPDIR", "/t"),
            ("KITTY_PID", "5"),
            ("KITTY_LISTEN_ON", "unix:/s"),
            ("CCWORLD_KITTY_SOCKET", "/s"),
        ];
        let env = pairs(&[kept, dropped].concat());
        let mut want = pairs(&kept);
        want.extend(pairs(&[NO_REMOTE]));
        assert_eq!(without_remote(&env), want);
        assert_eq!(without_remote(&pairs(&[])), pairs(&[NO_REMOTE]));
    }

    #[test]
    fn a_place_is_read_back_from_the_words_that_name_it() {
        assert_eq!(place(&runs_on(Some("ttys004"), 7)), Some("on ttys004"));
        assert_eq!(place(&runs_on(None, 7)), Some("as pid 7"));
        assert_eq!(place("kitty refused: no"), None);
    }

    #[test]
    fn the_variable_overrides_the_list() {
        let kitty = ("TERM", "xterm-kitty");
        let quadrants = [kitty, ("CCWORLD_BLOCKS", "quadrants")];
        assert_eq!(host(&quadrants), (true, false));
        assert_eq!(host(&[("CCWORLD_BLOCKS", "octants")]), (false, true));
        assert_eq!(host(&[kitty, ("CCWORLD_BLOCKS", "what")]), (true, true));
    }
}
