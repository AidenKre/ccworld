//! The words for a turn that ended with background work running (decision 0198).
//!
//! Must not know: files, pixels, the terminal.

use super::{SEP, Seg, Tone, ago, seg};
use crate::model::types::{Activity, Session};

/// `1 task`, `2 tasks`.
pub(super) fn counted(n: u32, noun: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {noun}{s}")
}

/// The label's figure for an ended turn: how long ago, as long as it has something to say.
pub(super) fn figure(
    since_ms: u64,
    agents: u32,
    seen: bool,
    now_ms: u64,
) -> Option<(String, Tone)> {
    let age = || ago(now_ms.saturating_sub(since_ms));
    if agents > 0 {
        Some((format!(" ended {}", age()), Tone::Text))
    } else {
        (!seen).then(|| (format!(" done {}", age()), Tone::Good))
    }
}

/// What the label adds when only tasks are left. With agents out their count says enough, and
/// a label has little room.
pub(super) fn tasks_tag(s: &Session) -> Option<[Seg; 2]> {
    let Activity::Background {
        agents: 0, tasks, ..
    } = s.activity
    else {
        return None;
    };
    Some([seg(SEP, Tone::Dim), seg(counted(tasks, "task"), Tone::Text)])
}

/// What the panel says of a turn that ended `age` ago with background work running, and how
/// loudly: it asks for the person only once no agent is left and nobody has looked.
pub(super) fn line(age: &str, agents: u32, tasks: u32, seen: bool) -> (String, Tone) {
    let mut text = format!("turn ended {age} ago");
    if agents > 0 {
        text = format!("{text}{SEP}{} still working", counted(agents, "agent"));
    }
    if tasks > 0 {
        text = format!("{text}{SEP}{} still running", counted(tasks, "task"));
    }
    let tone = match (agents, seen) {
        (0, false) => Tone::Good,
        (0, true) => Tone::Quiet,
        _ => Tone::Text,
    };
    (text, tone)
}
