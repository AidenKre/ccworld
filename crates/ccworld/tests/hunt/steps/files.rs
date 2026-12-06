//! The rows of the generator's table that damage or reshape the files around a session: stray
//! session files, event files, file ages, status line snapshots and the `date` command. The
//! numbers worth trying are the sizes and ages at which the app's limits sit, read from the
//! app's own constants.
//!
//! Must not know: how a step is carried out, or what the rules say.

use ccworld::events::MAX_LINE;
use ccworld::events::reader::RECENT_MS;
use ccworld::hook::PRUNE_AGE_MS;

use super::draw::Draw;
use super::{EvShape, Step, Stray, pick};
use crate::payload;

/// How many strays a run can have: each gets a pid of its own.
pub(crate) const STRAYS: usize = 4;

/// How many scripts the `date` command has (`case/zone.rs`).
pub(crate) const ZONES: u8 = 8;

/// Line lengths at which the reader's limit sits: one short of it, at it, and one over.
pub(crate) fn line_edges() -> [u16; 3] {
    let at = u16::try_from(MAX_LINE).unwrap_or(u16::MAX);
    [at - 1, at, at + 1]
}

/// File ages, in seconds, at which the app changes its mind: the age a recent file counts as
/// recent to and the age at which a stale file is pruned, each with one second either side.
pub(crate) fn age_edges() -> Vec<u32> {
    let secs = |ms: u64| u32::try_from(ms / 1_000).unwrap_or(u32::MAX);
    let mut out = Vec::new();
    for at in [secs(RECENT_MS), secs(PRUNE_AGE_MS)] {
        out.extend([at - 1, at, at + 1]);
    }
    out.extend([0, 60]);
    out
}

/// A stray session file.
pub(super) fn stray(d: &mut Draw) -> Step {
    Step::Stray {
        n: u8::try_from(pick(d.r, STRAYS)).unwrap_or(0),
        shape: Stray::ALL[pick(d.r, Stray::ALL.len())],
    }
}

/// A change to a session's event file: mostly a line or damage, now and then a rotation.
pub(super) fn events(d: &mut Draw) -> Step {
    let slot = d.slot(false);
    let shape = match d.r.below(12) {
        0 => EvShape::Rotate,
        1 => EvShape::Delete,
        2..=6 => {
            let edges = line_edges();
            let len = if d.r.below(4) == 0 {
                u16::try_from(d.r.below(9_000)).unwrap_or(0)
            } else {
                edges[pick(d.r, edges.len())]
            };
            EvShape::Line(len)
        }
        _ => {
            let seed = d.r.next_u64();
            EvShape::Bytes(payload::noise(seed, 1 + pick(d.r, 200)))
        }
    };
    Step::Events { slot, shape }
}

/// Event files and a snapshot made older.
pub(super) fn age(d: &mut Draw) -> Step {
    let slot = d.slot(false);
    let edges = age_edges();
    let secs = if d.r.below(2) == 0 {
        edges[pick(d.r, edges.len())]
    } else {
        d.r.below(10 * 86_400)
    };
    Step::Age { slot, secs }
}

/// A new snapshot of a session's plan usage.
pub(super) fn snapshot(d: &mut Draw) -> Step {
    let slot = d.slot(false);
    let seed = d.r.next_u64();
    Step::Snapshot {
        slot,
        text: payload::snapshot(slot, seed),
    }
}

/// A new answer of the `date` command.
pub(super) fn zone(d: &mut Draw) -> Step {
    Step::Zone(u8::try_from(pick(d.r, usize::from(ZONES))).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_edges_sit_one_either_side_of_the_limit() {
        let [under, at, over] = line_edges();
        assert_eq!(usize::from(at), MAX_LINE);
        assert_eq!((at - under, over - at), (1, 1));
    }

    #[test]
    fn age_edges_hold_the_prune_age_and_the_recent_window_with_a_second_either_side() {
        let edges = age_edges();
        let week = u32::try_from(PRUNE_AGE_MS / 1_000).unwrap();
        let recent = u32::try_from(RECENT_MS / 1_000).unwrap();
        for at in [week, recent] {
            for s in [at - 1, at, at + 1] {
                assert!(edges.contains(&s), "{s}");
            }
        }
        assert!(edges.contains(&0));
    }
}
