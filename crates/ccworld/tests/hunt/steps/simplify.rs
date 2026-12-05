//! How a failing list of steps is made simpler: a step in place, or the list as a whole.
//!
//! Must not know: how a step is carried out or which rule a failure broke; the shrinker asks
//! the run whether a simpler list still fails.

use super::{Ev, EvShape, Fault, Line, SIZE, Step, slot_of};
use crate::payload::HOSTILE_SHAPES;

/// Simpler versions of a step: smaller numbers, lower slots, the plainest name and seed, a size
/// nearer the boundary. Every one differs from the step and is smaller by some count, so
/// repeated use ends.
pub(crate) fn simplify(step: &Step) -> Vec<Step> {
    let mut out = Vec::new();
    match step {
        Step::Start { slot, name } if *name > 0 => out.push(Step::Start {
            slot: *slot,
            name: 0,
        }),
        Step::Wait(ms) if *ms > 200 => {
            out.push(Step::Wait(200));
            out.push(Step::Wait(ms / 2));
        }
        Step::Jump(s) if *s != 0 => {
            out.push(Step::Jump(s / 2));
            if s.abs() > 1 {
                out.push(Step::Jump(s.signum()));
            }
        }
        Step::Resize(c, r) => out.extend(smaller_sizes(*c, *r).map(|(c, r)| Step::Resize(c, r))),
        Step::Transcript {
            slot,
            line: Line::Huge(kb),
        } if *kb > 1 => {
            out.push(Step::Transcript {
                slot: *slot,
                line: Line::Huge(kb / 2),
            });
        }
        Step::Bytes { bytes, cut } => {
            out.extend(
                smaller_bytes(bytes)
                    .into_iter()
                    .map(|bytes| Step::Bytes { bytes, cut: *cut }),
            );
            if *cut != 0 {
                out.push(Step::Bytes {
                    bytes: bytes.clone(),
                    cut: 0,
                });
            }
        }
        Step::Storm(sizes) => out.extend(smaller_storms(sizes).into_iter().map(Step::Storm)),
        Step::Fault(Fault::Remote(words)) => out.extend(
            simpler_text(words)
                .into_iter()
                .map(|w| Step::Fault(Fault::Remote(w))),
        ),
        Step::FocusSession(n) if *n > 0 => out.push(Step::FocusSession(n / 2)),
        Step::Events { slot, shape } => out.extend(simpler_events(*slot, shape)),
        Step::Snapshot { slot, text } => out.extend(
            few(simpler_text(text), text.len())
                .into_iter()
                .map(|text| Step::Snapshot { slot: *slot, text }),
        ),
        Step::Age { slot, secs } if *secs > 0 => out.extend(
            [0, secs / 2]
                .into_iter()
                .filter(|s| s != secs)
                .map(|secs| Step::Age { slot: *slot, secs }),
        ),
        Step::Stray { n, shape } if *n > 0 => out.push(Step::Stray {
            n: 0,
            shape: *shape,
        }),
        Step::Zone(z) if *z > 0 => out.push(Step::Zone(0)),
        Step::Transcript {
            slot,
            line: Line::Model(m),
        } if *m > 0 => out.push(Step::Transcript {
            slot: *slot,
            line: Line::Model(0),
        }),
        Step::Hook {
            slot,
            ev: Ev::Hostile(seed),
        } => {
            // The shape is the seed modulo the number of shapes, so the first keeps it.
            let kept = seed % HOSTILE_SHAPES;
            for s in [kept, 0] {
                if s != *seed {
                    out.push(Step::Hook {
                        slot: *slot,
                        ev: Ev::Hostile(s),
                    });
                }
            }
        }
        _ => {}
    }
    if let Some(plain) = plain_seed(step) {
        out.push(plain);
    }
    if let Some(slot) = slot_of(step).filter(|s| *s > 0) {
        out.push(with_slot(step, slot / 2));
    }
    out
}

/// The largest payload whose every one-byte cut is tried; bigger ones are only halved, because
/// there are as many cuts as bytes and each is as long as the payload.
const CUT_EACH_UP_TO: usize = 512;

/// Simpler byte payloads: all of `simpler_bytes` for a short one, only the empty payload and the
/// two halves for a long one.
fn smaller_bytes(bytes: &[u8]) -> Vec<Vec<u8>> {
    if bytes.len() <= CUT_EACH_UP_TO {
        return simpler_bytes(bytes);
    }
    let mid = bytes.len() / 2;
    vec![Vec::new(), bytes[mid..].to_vec(), bytes[..mid].to_vec()]
}

/// Simpler storms: each size dropped, then each size made simpler as a resize is.
fn smaller_storms(sizes: &[(u16, u16)]) -> Vec<Vec<(u16, u16)>> {
    let mut out = Vec::new();
    for at in 0..sizes.len() {
        let mut dropped = sizes.to_vec();
        dropped.remove(at);
        out.push(dropped);
    }
    for (at, &(c, r)) in sizes.iter().enumerate() {
        for size in smaller_sizes(c, r) {
            let mut list = sizes.to_vec();
            list[at] = size;
            out.push(list);
        }
    }
    out
}

/// The step with its seed replaced by 0, when it has one that is not 0 already.
fn plain_seed(step: &Step) -> Option<Step> {
    use super::{Ev, FileKind};
    let mut s = step.clone();
    let (Step::Hook {
        ev: Ev::Junk(seed), ..
    }
    | Step::File {
        kind: FileKind::Torn(seed) | FileKind::Garbage(seed),
        ..
    }
    | Step::Transcript {
        line: Line::Torn(seed) | Line::Garbage(seed),
        ..
    }) = &mut s
    else {
        return None;
    };
    if *seed == 0 {
        return None;
    }
    *seed = 0;
    Some(s)
}

/// Sizes nearer the boundary than (`c`, `r`), the boundary itself first. A size keeps the
/// parity of its distance to the boundary, because the picture is centred and an odd margin
/// puts its cells on other columns than an even one.
fn smaller_sizes(c: u16, r: u16) -> std::vec::IntoIter<(u16, u16)> {
    let (cols, rows) = (nearer(c, SIZE.0), nearer(r, SIZE.1));
    let mut out = Vec::new();
    if (c, r) != SIZE {
        out.push(SIZE);
    }
    for (&nc, &nr) in cols.iter().zip(&rows) {
        out.push((nc, nr));
    }
    out.extend(cols.iter().map(|&nc| (nc, r)));
    out.extend(rows.iter().map(|&nr| (c, nr)));
    let mut unique: Vec<(u16, u16)> = Vec::new();
    for size in out {
        if size != (c, r) && !unique.contains(&size) {
            unique.push(size);
        }
    }
    unique.into_iter()
}

/// Values between `v` and `boundary` (not the boundary) whose distance to it has the parity of
/// `v`'s: half the distance, then two less.
fn nearer(v: u16, boundary: u16) -> Vec<u16> {
    let d = i32::from(v) - i32::from(boundary);
    let sign = d.signum();
    let mut half = d / 2;
    if (d - half) % 2 != 0 {
        half += sign;
    }
    [half, d - 2 * sign]
        .into_iter()
        .filter(|n| n.abs() < d.abs() && n.abs() >= 1)
        .filter_map(|n| u16::try_from(i32::from(boundary) + n).ok())
        .collect()
}

/// `step` with its slot replaced.
fn with_slot(step: &Step, to: u8) -> Step {
    let mut s = step.clone();
    match &mut s {
        Step::Start { slot, .. }
        | Step::Hook { slot, .. }
        | Step::File { slot, .. }
        | Step::Transcript { slot, .. }
        | Step::Gone { slot, .. }
        | Step::Tear { slot }
        | Step::Events { slot, .. }
        | Step::Age { slot, .. }
        | Step::Snapshot { slot, .. } => *slot = to,
        _ => {}
    }
    s
}

/// The candidates of a payload `len` long, all of them when it is short; for a long one the
/// first three (the empty one and the halves) and the last (the plainest), because a candidate
/// per dropped item would cost more to try than the shrink may spend.
fn few<T>(mut all: Vec<T>, len: usize) -> Vec<T> {
    const SHORT: usize = 200;
    if len <= SHORT || all.len() <= 4 {
        return all;
    }
    let last = all.pop();
    all.truncate(3);
    all.extend(last);
    all
}

/// Simpler versions of a change to an event file: a line of the shortest length or half the
/// length, and bytes made shorter and plainer.
fn simpler_events(slot: u8, shape: &EvShape) -> Vec<Step> {
    let make = |shape| Step::Events { slot, shape };
    match shape {
        EvShape::Line(n) if *n > 0 => {
            let mut lens = vec![0, n / 2];
            lens.dedup();
            lens.into_iter()
                .filter(|l| l != n)
                .map(|l| make(EvShape::Line(l)))
                .collect()
        }
        EvShape::Bytes(bytes) => few(simpler_bytes(bytes), bytes.len())
            .into_iter()
            .map(|b| make(EvShape::Bytes(b)))
            .collect(),
        EvShape::Rotate => vec![make(EvShape::Delete)],
        _ => vec![],
    }
}

/// Simpler versions of a whole list: all adjacent waits merged, then each adjacent pair of
/// waits merged, then the slots in use renumbered to the smallest free ones. Each is shorter
/// than the list or differs from it, and renumbering twice changes nothing, so repeated use
/// ends.
pub(crate) fn rewrites(steps: &[Step]) -> Vec<Vec<Step>> {
    let mut out = Vec::new();
    let pairs: Vec<usize> = (1..steps.len())
        .filter(|&i| matches!((&steps[i - 1], &steps[i]), (Step::Wait(_), Step::Wait(_))))
        .collect();
    if pairs.len() > 1 {
        let mut all: Vec<Step> = Vec::new();
        for step in steps {
            match (all.last_mut(), step) {
                (Some(Step::Wait(a)), Step::Wait(b)) => *a = a.saturating_add(*b),
                _ => all.push(step.clone()),
            }
        }
        out.push(all);
    }
    for i in pairs {
        let (Step::Wait(a), Step::Wait(b)) = (&steps[i - 1], &steps[i]) else {
            continue;
        };
        let mut list = steps.to_vec();
        list[i - 1] = Step::Wait(a.saturating_add(*b));
        list.remove(i);
        out.push(list);
    }
    let mut used: Vec<u8> = steps.iter().filter_map(slot_of).collect();
    used.sort_unstable();
    used.dedup();
    let squeezed: Vec<Step> = steps
        .iter()
        .map(|s| match slot_of(s) {
            Some(slot) => {
                let at = used.iter().position(|u| *u == slot).unwrap_or(0);
                with_slot(s, u8::try_from(at).unwrap_or(slot))
            }
            None => s.clone(),
        })
        .collect();
    if squeezed != steps {
        out.push(squeezed);
    }
    out
}

/// Shorter and plainer versions of a string payload: the empty string, each half, the string
/// with one char dropped, and all its non-ASCII chars made `a`. None equals `text`.
pub(crate) fn simpler_text(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    if chars.is_empty() {
        return out;
    }
    out.push(String::new());
    let mid = chars.len() / 2;
    if mid > 0 {
        out.push(chars[mid..].iter().collect());
        out.push(chars[..mid].iter().collect());
    }
    for at in 0..chars.len() {
        let mut dropped = chars.clone();
        dropped.remove(at);
        out.push(dropped.into_iter().collect());
    }
    let plain: String = chars
        .iter()
        .map(|c| if c.is_ascii() { *c } else { 'a' })
        .collect();
    out.push(plain);
    out.retain(|s| s != text);
    out.dedup();
    out
}

/// Shorter and plainer versions of a byte payload: empty, each half, one byte dropped, and the
/// bytes at 0x80 and above made `a`. None equals `bytes`.
pub(crate) fn simpler_bytes(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    if bytes.is_empty() {
        return out;
    }
    out.push(Vec::new());
    let mid = bytes.len() / 2;
    if mid > 0 {
        out.push(bytes[mid..].to_vec());
        out.push(bytes[..mid].to_vec());
    }
    for at in 0..bytes.len() {
        let mut dropped = bytes.to_vec();
        dropped.remove(at);
        out.push(dropped);
    }
    out.push(
        bytes
            .iter()
            .map(|b| if b.is_ascii() { *b } else { b'a' })
            .collect(),
    );
    out.retain(|b| b != bytes);
    out.dedup();
    out
}

#[cfg(test)]
mod tests;
