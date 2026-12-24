//! Which terminal ccworld is in, as far as the environment says: whether it is kitty, and
//! whether it can be expected to draw octants. Read from variables alone, so that start-up
//! waits for no answer (docs/decisions/0210).
//!
//! Must not know: escape sequences, sessions.

use std::collections::BTreeMap;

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
    use super::Host;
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
    fn the_variable_overrides_the_list() {
        let kitty = ("TERM", "xterm-kitty");
        let quadrants = [kitty, ("CCWORLD_BLOCKS", "quadrants")];
        assert_eq!(host(&quadrants), (true, false));
        assert_eq!(host(&[("CCWORLD_BLOCKS", "octants")]), (false, true));
        assert_eq!(host(&[kitty, ("CCWORLD_BLOCKS", "what")]), (true, true));
    }
}
