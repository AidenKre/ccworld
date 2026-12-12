//! How a label's words are cut into at most two lines for a width.
//!
//! Must not know: where a label hangs, ships, the grid.

use crate::text::width;
use crate::ui::text::{SEP, Seg, Tone, fit};

/// Cells a run of segments occupies.
fn cells(segs: &[Seg]) -> usize {
    segs.iter().map(|(t, _)| width(t)).sum()
}

/// The longest start of `name` that ends before a space and takes at most `room` cells, and the
/// rest of the name after that space; `None` when no space qualifies or the start would be blank.
fn break_name(name: &str, room: usize) -> Option<(String, String)> {
    let mut used = 0;
    let mut at = None;
    for (i, c) in name.chars().enumerate() {
        if used > room {
            break;
        }
        if c == ' ' && used > 0 {
            at = Some(i);
        }
        used += width(c.encode_utf8(&mut [0; 4]));
    }
    let i = at?;
    let head: String = name.chars().take(i).collect();
    let head = head.trim_end().to_string();
    (!head.is_empty()).then(|| (head, name.chars().skip(i + 1).collect()))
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

/// The lines of `segs`, the first of which is its name, in `room` cells: one line when it all
/// fits; else the name on the first line and the rest, figure and extras, on a second, broken
/// at the space between them. A name too long for a line is broken at the last space that fits
/// and its remainder goes on the second line; a name of one long word is cut with `…`. The
/// second line is cut with `…` where it does not fit. At most two lines, none with no room.
pub(super) fn wrap(segs: &[Seg], room: usize) -> Vec<Vec<Seg>> {
    let Some((name, rest)) = segs.split_first() else {
        return Vec::new();
    };
    if room == 0 {
        return Vec::new();
    }
    if cells(segs) <= room {
        return vec![segs.to_vec()];
    }
    let (first, mut second) = if width(&name.0) <= room {
        (vec![name.clone()], Vec::new())
    } else if let Some((head, tail)) = break_name(&name.0, room) {
        (vec![(head, name.1)], vec![(tail, name.1)])
    } else {
        (fit(std::slice::from_ref(name), room), Vec::new())
    };
    second.extend_from_slice(rest);
    let second = fit(&second_line(second), room);
    if second.is_empty() {
        vec![first]
    } else {
        vec![first, second]
    }
}
