//! The rules about a run over time: a notice once per event, changed cells within the budget,
//! memory that stays bounded, and a terminal given back (rules 5 to 8).
//!
//! Must not know: how the run is driven, or the app's types.

use std::collections::VecDeque;

use ccworld::app::run::{ASK_DEADLINE_MS, HOLD_MS};
use ccworld::model::fleet::PENDING_IDS;
use ccworld::model::notify::KEEP_KEYS;
use ccworld::world::distress::{FLARE_FALL_MS, FLARE_RISE_MS};
use ccworld::world::frost::FREEZE_MS;
use ccworld::world::ice::THAW_MS;
use ccworld::world::motion::{STARTUP_SAIL_MAX_MS, VOYAGE_MAX_MS};
use ccworld::world::spotlight::GLIDE_MS;
use ccworld::world::sweep::{SWEEP_HOLD_MS, SWEEP_MS};
use ccworld_term::Notification;
use ccworld_term::testutil::Screen;

/// Settled frames the changed-cell mean is taken over: four seconds at 5 fps, one full repaint
/// of the sea (the slowest layer) per window.
pub(super) const WINDOW: usize = 20;

/// How long after a one-shot event the frames are not judged: the longest of the app's own
/// durations for voyages, the start-up sail-in, flares, freeze-over, thaw, the compaction sweep
/// and the spotlight glide. The 10% budget is for ambient frames; these are measured, not held.
pub(super) fn settle_ms() -> u64 {
    let durations = [
        VOYAGE_MAX_MS,
        STARTUP_SAIL_MAX_MS,
        FLARE_RISE_MS + FLARE_FALL_MS,
        FREEZE_MS,
        THAW_MS,
        SWEEP_MS + SWEEP_HOLD_MS,
        GLIDE_MS,
    ];
    durations.into_iter().max().unwrap_or(0)
}

/// Whether a forward clock jump of `ms` is longer than any one-shot lasts (`settle_ms`): real
/// time passing then starts one-shot motion, so the frames after it are not ambient ones and
/// rule 6 does not judge them until they settle.
pub(crate) fn is_leap(ms: u64) -> bool {
    ms > settle_ms()
}

/// Changed cells an ambient frame may average, as a share of the screen (CONSTRAINTS.md).
const BUDGET_PERCENT: usize = 10;
/// Notices held for a focus answer, and focus checks remembered, never pass this (the app's cap).
const HELD_MAX: usize = 64;

/// Rule 5: a notice with the same title and words as an earlier one needs the session to have
/// entered an attention state again in between; `reentries` counts those. When the run reports
/// each entry itself (`by_input`) every notice has an entry of its own, repeated or not. The
/// plan limit's notice is the exception that allows none: R50 sends one in total per reset
/// time, whatever the sessions do, and its words name the reset time.
pub(super) fn one_notice_per_event(
    sent: &[Notification],
    reentries: usize,
    by_input: bool,
) -> Result<(), String> {
    let repeated = |n: &Notification, before: &[Notification]| {
        before
            .iter()
            .any(|m| m.title == n.title && m.body == n.body)
    };
    let again = sent
        .iter()
        .enumerate()
        .find(|(i, n)| n.title == LIMIT_TITLE && repeated(n, &sent[..*i]));
    if let Some((_, n)) = again {
        return Err(format!(
            "rule 5: the plan limit's notice was sent again ({:?})",
            n.body
        ));
    }
    let others: Vec<&Notification> = sent.iter().filter(|n| n.title != LIMIT_TITLE).collect();
    let repeats = others
        .iter()
        .enumerate()
        .filter(|(i, n)| {
            others[..*i]
                .iter()
                .any(|m| m.title == n.title && m.body == n.body)
        })
        .count();
    let unearned = if by_input { others.len() } else { repeats };
    if unearned <= reentries {
        return Ok(());
    }
    let last = sent.last().map(|n| format!("{:?} {:?}", n.title, n.body));
    if repeats > reentries {
        return Err(format!(
            "rule 5: {repeats} notices repeat an event, {reentries} new events ({last:?})"
        ));
    }
    Err(format!(
        "rule 5: {} notices, {reentries} new events ({last:?})",
        others.len()
    ))
}

/// The title of the one notice that is about no window, so no focus check can stop it.
const LIMIT_TITLE: &str = "Plan limit reached";

/// Rule 5 (R50): while the terminal has answered every focus check by naming every window asked
/// about for `focused_ticks` ticks in a row, which outlasts a check in flight and the hold, no
/// notice about a session is sent: its window is the focused one. `fresh` are the notices sent
/// since the last tick.
pub(super) fn none_while_focused(
    fresh: &[Notification],
    focused_ticks: u64,
    tick_ms: u64,
) -> Result<(), String> {
    let quiet = (ASK_DEADLINE_MS + HOLD_MS).div_ceil(tick_ms.max(1)) + 2;
    match fresh.iter().find(|n| n.title != LIMIT_TITLE) {
        Some(n) if focused_ticks >= quiet => Err(format!(
            "rule 5: a notice was sent for a window the terminal said was focused ({:?})",
            n.title
        )),
        _ => Ok(()),
    }
}

/// Rule 6: once a full window of frames is in, the mean changed cells stay within the budget.
pub(super) fn within_budget(changed: &VecDeque<usize>, cells: usize) -> Result<(), String> {
    if changed.len() < WINDOW {
        return Ok(());
    }
    let total: usize = changed.iter().sum();
    let budget = WINDOW * cells * BUDGET_PERCENT / 100;
    if total > budget {
        return Err(format!(
            "rule 6: {} cells changed per frame over {WINDOW} frames, the budget is {} of {cells}",
            total / WINDOW,
            budget / WINDOW
        ));
    }
    Ok(())
}

/// Rule 7: what the app holds is sized by its live sessions and each structure's own cap.
/// `known` is the fewest and most sessions the model allows, when the caller has it.
pub(super) fn bounded(
    (live, held, asked, pending, keys): (usize, usize, usize, usize, usize),
    known: Option<(usize, usize)>,
) -> Result<(), String> {
    let checks = [
        ("held notices", held, HELD_MAX),
        ("focus checks remembered", asked, HELD_MAX),
        ("ids waiting for a file", pending, PENDING_IDS),
        ("notifier keys", keys, live + KEEP_KEYS + 2),
    ];
    for (what, size, cap) in checks {
        if size > cap {
            return Err(format!("rule 7: {size} {what}, the cap is {cap}"));
        }
    }
    match known {
        Some((few, many)) if !(few..=many).contains(&live) => Err(format!(
            "rule 7: the app holds {live} sessions, the model {few} to {many}"
        )),
        _ => Ok(()),
    }
}

/// Rule 8: the alternate screen is left, the cursor shown and the modes ccworld set are off.
pub(super) fn terminal_restored(screen: &Screen) -> Result<(), String> {
    if screen.alt_screen() {
        return Err("rule 8: the alternate screen was not left".to_string());
    }
    if !screen.cursor_visible() {
        return Err("rule 8: the cursor was left hidden".to_string());
    }
    let left_on = [1004, 2004, 2026, 2048]
        .into_iter()
        .find(|&m| screen.mode(m));
    match left_on {
        Some(m) => Err(format!("rule 8: mode {m} was left on")),
        None => Ok(()),
    }
}
