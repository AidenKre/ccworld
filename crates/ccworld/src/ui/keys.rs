//! The keys of the map, listed once: the hint under the panel and the legend are both drawn
//! from this list.
//!
//! Must not know: what a key does when pressed, the terminal.

use std::sync::LazyLock;

/// One key, or a few that belong together.
pub struct Binding {
    /// The keys as they are written.
    pub keys: &'static str,
    /// What they do, as the legend says it.
    pub does: &'static str,
    /// What the hint under the panel says of them; `None` for a key only the legend lists, as
    /// the hint has no room for every one.
    pub hint: Option<&'static str>,
    /// The porthole's: listed only where the terminal can open one.
    pub porthole: bool,
}

/// Every key of the map, in the order shown.
pub const BINDINGS: [Binding; 15] = [
    key(
        "h j k l, arrows",
        "move to the ship that way",
        Some("hjkl move"),
    ),
    key(
        "Tab, Shift-Tab",
        "next or last one that needs you, then hidden ships",
        Some("Tab next"),
    ),
    key("n", "highlight the next one that needs you", None),
    key("Enter", "switch to the selected session", Some("Enter go")),
    porthole(
        "p",
        "look into the selected session's window",
        Some("p porthole"),
    ),
    porthole("i", "in the porthole: type to that session", None),
    porthole("Ctrl-]", "stop typing", None),
    porthole(
        "↑ ↓, PgUp PgDn",
        "scroll the session (G: back to the end)",
        None,
    ),
    key("r", "rename the selected session", Some("r rename")),
    key(
        "L",
        "select the lighthouse (the keeper)",
        Some("L lighthouse"),
    ),
    key("s", "settings", Some("s settings")),
    key("u", "token usage", Some("u usage")),
    key(
        "w",
        "the watch: what happened in the last hours",
        Some("w watch"),
    ),
    key("q, Ctrl-C", "quit", Some("q quit")),
    key("?", "this box", Some("? help")),
];

const fn key(keys: &'static str, does: &'static str, hint: Option<&'static str>) -> Binding {
    Binding {
        keys,
        does,
        hint,
        porthole: false,
    }
}

const fn porthole(keys: &'static str, does: &'static str, hint: Option<&'static str>) -> Binding {
    Binding {
        porthole: true,
        ..key(keys, does, hint)
    }
}

/// The keys to list, the porthole's among them only when `porthole`, as the terminal can then
/// open one.
pub fn listed(porthole: bool) -> impl Iterator<Item = &'static Binding> {
    BINDINGS.iter().filter(move |b| porthole || !b.porthole)
}

/// The hint under the panel, which names the porthole only when `porthole`.
#[must_use]
pub fn hint(porthole: bool) -> &'static str {
    static HINTS: LazyLock<[String; 2]> = LazyLock::new(|| {
        [false, true].map(|porthole| {
            let shown: Vec<&str> = listed(porthole).filter_map(|b| b.hint).collect();
            shown.join(crate::ui::text::SEP)
        })
    });
    &HINTS[usize::from(porthole)]
}
