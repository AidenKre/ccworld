//! Counts what a hunt reached: states sessions entered, transitions between them, overlays
//! opened, size classes, kinds of step and motifs, and says which rows of that table were
//! reached too few times to trust, so that a gap in the generator shows as a number.
//!
//! Must not know: how a run is carried out or what the rules say; it is told what happened.

use std::collections::BTreeMap;

use crate::rules::State;
use crate::steps::{MOTIFS, Step};

/// A row reached fewer times than this in a hunt is listed as rarely reached.
pub(crate) const RARE: u64 = 20;

/// Every kind of step, as [`step_kind`] names it.
const STEP_KINDS: [&str; 24] = [
    "Start",
    "Hook",
    "File",
    "Transcript",
    "Gone",
    "Tear",
    "Wait",
    "Jump",
    "Press",
    "Focus",
    "Resize",
    "Hooks",
    "Dir",
    "Stray",
    "Events",
    "Age",
    "Snapshot",
    "Zone",
    "Bytes",
    "Storm",
    "Fault",
    "FocusSession",
    "Restart",
    "Clear",
];

/// Every state a session can be in.
const STATES: [State; 7] = [
    State::Working,
    State::Ended,
    State::Idle,
    State::Blocked,
    State::Done,
    State::Limit,
    State::Error,
];

/// Every overlay the app shows over the picture.
const OVERLAYS: [&str; 2] = ["settings", "flash"];

/// Every size class of the window.
const SIZES: [&str; 3] = ["small", "picture", "fine"];

/// The name of a kind of step.
pub(crate) fn step_kind(step: &Step) -> &'static str {
    match step {
        Step::Start { .. } => "Start",
        Step::Hook { .. } => "Hook",
        Step::File { .. } => "File",
        Step::Transcript { .. } => "Transcript",
        Step::Gone { .. } => "Gone",
        Step::Tear { .. } => "Tear",
        Step::Wait(_) => "Wait",
        Step::Jump(_) => "Jump",
        Step::Press(_) => "Press",
        Step::Focus(_) => "Focus",
        Step::Resize(..) => "Resize",
        Step::Hooks(_) => "Hooks",
        Step::Dir(_) => "Dir",
        Step::Stray { .. } => "Stray",
        Step::Events { .. } => "Events",
        Step::Age { .. } => "Age",
        Step::Snapshot { .. } => "Snapshot",
        Step::Zone(_) => "Zone",
        Step::Bytes { .. } => "Bytes",
        Step::Storm(_) => "Storm",
        Step::Fault(_) => "Fault",
        Step::FocusSession(_) => "FocusSession",
        Step::Restart => "Restart",
        Step::Clear { .. } => "Clear",
    }
}

/// How big a window is: `small` shows only a notice (under 136 x 40), `fine` is 272 x 80 and up,
/// `picture` is between. The picture fills all three alike; the classes keep the harbour's old
/// size steps in view, as the hunt's window sizes still cluster there.
pub(crate) fn size_class(cols: u16, rows: u16) -> &'static str {
    if cols < 136 || rows < 40 {
        "small"
    } else if cols >= 272 && rows >= 80 {
        "fine"
    } else {
        "picture"
    }
}

/// Hits per row, a row being a kind (`state`, `transition`, ...) and a name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Cover(BTreeMap<String, u64>);

impl Cover {
    /// Counts one hit of the row `name` of `kind`.
    pub(crate) fn hit(&mut self, kind: &str, name: &str) {
        *self.0.entry(format!("{kind} {name}")).or_insert(0) += 1;
    }

    /// The hits of one row.
    pub(crate) fn count(&self, kind: &str, name: &str) -> u64 {
        self.0.get(&format!("{kind} {name}")).copied().unwrap_or(0)
    }

    /// These counts and `more` together.
    pub(crate) fn plus(mut self, more: Cover) -> Cover {
        for (row, n) in more.0 {
            *self.0.entry(row).or_insert(0) += n;
        }
        self
    }

    /// Whether nothing was counted.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// One line per kind with the count of each row, then the rows reached fewer than [`RARE`]
    /// times; empty when nothing was counted.
    pub(crate) fn lines(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut out = vec!["coverage:".to_owned()];
        let mut rare = Vec::new();
        for (kind, names) in universe() {
            let counts: Vec<String> = names
                .iter()
                .map(|name| {
                    let n = self.count(kind, name);
                    if n < RARE {
                        rare.push(format!("{kind} {name}={n}"));
                    }
                    format!("{name}={n}")
                })
                .collect();
            out.push(format!("  {kind}: {}", counts.join(" ")));
        }
        let said = if rare.is_empty() {
            "none".to_owned()
        } else {
            rare.join(", ")
        };
        out.push(format!("rarely reached (under {RARE}): {said}"));
        out.join("\n") + "\n"
    }
}

/// Every row there could be, by kind.
fn universe() -> Vec<(&'static str, Vec<String>)> {
    let states: Vec<String> = STATES.iter().map(|s| format!("{s:?}")).collect();
    let mut moves = Vec::new();
    for from in &states {
        for to in states.iter().filter(|to| *to != from) {
            moves.push(format!("{from}>{to}"));
        }
    }
    let strs = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect();
    vec![
        ("state", states),
        ("transition", moves),
        ("overlay", strs(&OVERLAYS)),
        ("size", strs(&SIZES)),
        ("step", strs(&STEP_KINDS)),
        ("motif", MOTIFS.iter().map(|m| format!("{m:?}")).collect()),
    ]
}

/// What the last tick looked like, so that a row is counted when it is entered, not for every
/// tick it lasts.
#[derive(Default)]
pub(crate) struct Seen {
    states: Vec<Option<State>>,
    settings: bool,
    flash: bool,
    size: Option<&'static str>,
}

impl Seen {
    /// Counts what this tick entered: each session's new state and the move to it, an overlay
    /// that opened, a size class the window came into.
    pub(crate) fn observe(
        &mut self,
        cover: &mut Cover,
        states: &[Option<State>],
        overlays: (bool, bool),
        size: (u16, u16),
    ) {
        self.states.resize(states.len(), None);
        for (before, after) in self.states.iter_mut().zip(states) {
            if let (Some(to), true) = (after, before != after) {
                cover.hit("state", &format!("{to:?}"));
                if let Some(from) = before {
                    cover.hit("transition", &format!("{from:?}>{to:?}"));
                }
            }
            *before = *after;
        }
        if overlays.0 && !self.settings {
            cover.hit("overlay", "settings");
        }
        if overlays.1 && !self.flash {
            cover.hit("overlay", "flash");
        }
        (self.settings, self.flash) = overlays;
        let class = size_class(size.0, size.1);
        if self.size != Some(class) {
            cover.hit("size", class);
        }
        self.size = Some(class);
    }
}

#[cfg(test)]
mod tests;
