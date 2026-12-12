//! How a label's words are cut into at most two lines for a width.
//!
//! Must not know: where a label hangs, ships, the grid.

use crate::text::width;
use crate::ui::text::{SEP, Seg, Tone, fit};

/// Cells a run of segments occupies.
fn cells(segs: &[Seg]) -> usize {
    segs.iter().map(|(t, _)| width(t)).sum()
}

/// What goes on a second line: `parts` without the separator or the spaces they start with.
fn second_line(mut parts: Vec<Seg>) -> Vec<Seg> {
    if parts
        .first()
        .is_some_and(|(t, tone)| (t.as_str(), *tone) == (SEP, Tone::Dim))
    {
        parts.remove(0);
    } else if let Some(first) = parts.first_mut() {
        first.0 = first.0.trim_start().to_string();
    }
    parts.retain(|(t, _)| !t.is_empty());
    parts
}

/// The lines of `segs`, the first of which is its name: one line when it all fits `first`
/// cells; else the name alone on the first line, cut with `…` to `first` cells, and the rest,
/// figure and extras, on a second of up to `second` cells, cut with `…` where it does not fit.
/// The name is what gives way: a figure is never cut for the sake of a name. At most two lines,
/// none with no room.
pub(super) fn wrap(segs: &[Seg], first: usize, second: usize) -> Vec<Vec<Seg>> {
    let Some((name, rest)) = segs.split_first() else {
        return Vec::new();
    };
    if first == 0 {
        return Vec::new();
    }
    if cells(segs) <= first {
        return vec![segs.to_vec()];
    }
    let head = fit(std::slice::from_ref(name), first);
    let tail = fit(&second_line(rest.to_vec()), second);
    if tail.is_empty() {
        vec![head]
    } else {
        vec![head, tail]
    }
}
