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
}

/// Every key of the map, in the order shown.
pub const BINDINGS: [Binding; 11] = [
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
    key(
        "n",
        "go to who needs you: the selected one first, then the next",
        None,
    ),
    key("Enter", "switch to the selected session", Some("Enter go")),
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
    Binding { keys, does, hint }
}

/// The hint under the panel.
#[must_use]
pub fn hint() -> &'static str {
    static HINT: LazyLock<String> = LazyLock::new(|| {
        let shown: Vec<&str> = BINDINGS.iter().filter_map(|b| b.hint).collect();
        shown.join(crate::ui::text::SEP)
    });
    &HINT
}
