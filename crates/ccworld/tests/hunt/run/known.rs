//! Names the failure classes that are already triaged, so that a hunt's report says
//! `known: <id>` beside a failure of one and nobody triages it twice.
//!
//! A label is only a note. The failure is still counted, still printed and still fails the run;
//! this module has no way to hide, skip or excuse a failure. Must not know: how a run is
//! carried out or what a rule means.

use crate::case::rule_of;
use crate::cover::step_kind;
use crate::steps::Step;

/// What a class says about the oracle having lost track of the run.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Lost {
    /// The oracle still knew the run.
    Not,
    /// It gave up for this reason.
    Because(&'static str),
}

/// One triaged class of failure.
pub(crate) struct Class {
    /// What the class is called in `known: <id>` and in `.notes/build/hunt/`.
    pub(crate) id: &'static str,
    /// The rule the failure line starts with, such as `rule 6`.
    pub(crate) rule: &'static str,
    /// Whether the oracle had lost track, and why.
    pub(crate) lost: Lost,
    /// Kinds of step of which the run must hold at least one.
    pub(crate) any: &'static [&'static str],
}

/// The classes, the first match winning. Add a row only after triaging the class; rows for
/// fixed bugs stay, so that a hunt on a build before the fix is still read at once.
pub(crate) const CLASSES: [Class; 5] = [
    Class {
        id: "hunt-bug-4",
        rule: "rule 6",
        lost: Lost::Not,
        any: &["Jump"],
    },
    Class {
        id: "hunt-bug-5",
        rule: "rule 4",
        lost: Lost::Not,
        any: &["Resize"],
    },
    Class {
        id: "seed-34-names",
        rule: "rule 6",
        lost: Lost::Because("a session has a name the labels cannot be matched to"),
        any: &["Start"],
    },
    Class {
        id: "seed-34-shared-name",
        rule: "rule 6",
        lost: Lost::Because("two sessions share a name"),
        any: &["Start"],
    },
    Class {
        id: "stray-file-sail-in",
        rule: "rule 6",
        lost: Lost::Not,
        any: &["Stray"],
    },
];

/// The id of the first class a failure belongs to: `line` is the failure, `lost` why the
/// oracle gave up in that run, `steps` the run.
pub(crate) fn label(line: &str, lost: Option<&str>, steps: &[Step]) -> Option<&'static str> {
    let rule = rule_of(line);
    CLASSES
        .iter()
        .find(|c| {
            let lost_ok = match (c.lost, lost) {
                (Lost::Not, None) => true,
                (Lost::Because(want), Some(got)) => want == got,
                _ => false,
            };
            lost_ok && c.rule == rule && steps.iter().any(|s| c.any.contains(&step_kind(s)))
        })
        .map(|c| c.id)
}

#[cfg(test)]
mod tests;
