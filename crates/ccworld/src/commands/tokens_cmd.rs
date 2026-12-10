//! `tokens --json` as the commands see it: the saved token history summed over one window and
//! printed as one line, read without writing anything (docs/decisions/0081).
//!
//! Must not know: how the history is collected, saved or folded, how transcripts are read, or
//! how the token table draws its rows.

use std::cell::RefCell;
use std::collections::BTreeSet;

use super::{Ctx, fail, program, say};
use crate::claude::tokens_file::{self, report};
use crate::cli::TokensWindow;
use crate::clock::{Offsets, system_date};
use crate::paths::Paths;
use crate::statusline::latest_seven_day;
use crate::sys::ensure_private_dir;
use crate::tokens::range::{Range, details, details_hours, query, query_hours};
use crate::tokens::{HOURLY_KEEP_S, History, OffsetAt};

/// An hour, in seconds.
const HOUR_S: u64 = 3600;

/// The length of the seven-day plan window, in seconds.
const WEEK_S: u64 = 7 * 86_400;

/// Why a window that does not end after it starts is refused.
const ENDS_FIRST: &str = "the window ends before it starts";

/// The window a sum is taken over, as the output names it.
#[derive(Debug, PartialEq, Eq)]
struct Chosen {
    /// `range`, `since` or `plan_window`.
    kind: &'static str,
    /// The table's step, for a range: day steps also take day totals.
    range: Option<Range>,
    /// The first instant summed, a whole hour or a local midnight; `None` for `all`.
    from_s: Option<u64>,
    /// The end of the last hour summed.
    until_s: u64,
}

/// What reading the state directory gave.
enum Found {
    /// The history as saved, and the paths it was read under.
    Saved(Paths, History),
    /// No history, no state directory, or no usable `HOME`.
    Nothing,
    /// The state directory or its `tokens` directory is open to other users.
    Refused,
}

/// Prints the saved token totals per session over `window` as one line of JSON, and returns
/// the exit status. With nothing to read, or a state directory others can read, it prints
/// `{}`, one line on standard error and gives 0, as `usage --json` does; a window that cannot
/// be summed from the hourly history gives one line on standard error and 1.
pub(super) fn token_totals(ctx: &mut Ctx, window: TokensWindow) -> u8 {
    let clock_ms = (ctx.now_ms)();
    let now_s = clock_ms / 1000;
    let (paths, history) = match found(ctx) {
        Found::Saved(paths, history) => (paths, history),
        Found::Nothing => return empty(ctx, "ccworld: no token history is saved"),
        Found::Refused => {
            return empty(
                ctx,
                "ccworld: state directory is not private to you; token history not read",
            );
        }
    };
    let date_path = program(&ctx.env, "date");
    let date = move |args: &[&str]| system_date(date_path.as_deref(), args);
    let offsets = RefCell::new(Offsets::new());
    let offset_at = |s| offsets.borrow_mut().at(s, now_s, &date);
    let plan_reset = || latest_seven_day(&paths.statusline_dir()).map(|w| w.resets_at_s);
    let chosen = match choose(window, now_s, &plan_reset, &offset_at) {
        Ok(chosen) => chosen,
        Err(reason) => return fail(ctx, &format!("ccworld: {reason}")),
    };
    let live = BTreeSet::new();
    let (table, detail) = match (chosen.range, chosen.from_s) {
        (Some(range), _) => (
            query(&history, range, now_s, &live, &offset_at),
            details(&history, range, now_s, &offset_at),
        ),
        (None, from_s) => {
            let from_s = from_s.unwrap_or(0);
            (
                query_hours(&history, from_s, chosen.until_s, &live, &offset_at),
                details_hours(&history, from_s, chosen.until_s),
            )
        }
    };
    let saved_ms = tokens_file::saved_at_ms(&tokens_file::dir(&paths.state_dir));
    let age_ms = saved_ms.map(|ms| clock_ms.saturating_sub(ms));
    let window = report::Window {
        kind: chosen.kind,
        range: chosen.range.map(Range::label),
        from_s: chosen.from_s,
        until_s: chosen.until_s,
    };
    let printed = report::line(
        &window,
        &table,
        &detail,
        &history,
        age_ms,
        history.backfill_done,
    );
    say(ctx.stdout, &printed);
    0
}

/// Prints `{}` and `reason` on standard error; 0.
fn empty(ctx: &mut Ctx, reason: &str) -> u8 {
    say(ctx.stderr, reason);
    say(ctx.stdout, "{}");
    0
}

/// The saved history, without creating, locking or setting aside anything: a directory that
/// is missing is not checked, as checking would make it.
fn found(ctx: &Ctx) -> Found {
    let Some(paths) = Paths::from_env(&ctx.env) else {
        return Found::Nothing;
    };
    let dir = tokens_file::dir(&paths.state_dir);
    for checked in [&paths.state_dir, &dir] {
        if std::fs::symlink_metadata(checked).is_err() {
            return Found::Nothing;
        }
        if ensure_private_dir(checked, ctx.uid).is_err() {
            return Found::Refused;
        }
    }
    match tokens_file::read_saved(&dir) {
        Some(history) => Found::Saved(paths, history),
        None => Found::Nothing,
    }
}

/// The window `window` names at `now_s`, or why it cannot be summed. A range is taken as the
/// table takes it. An `until` not after its `since` is refused as given. Any other window starts at the whole hour its start falls in and ends at
/// the end of the hour its end falls in, and must lie within the hourly history: what is older
/// has been folded into local days, which cannot be cut at an hour. `plan_reset` is asked only
/// for the plan window.
fn choose(
    window: TokensWindow,
    now_s: u64,
    plan_reset: &dyn Fn() -> Option<u64>,
    offset_at: OffsetAt,
) -> Result<Chosen, String> {
    let next_hour = ceil_hour(now_s.saturating_add(1));
    let (kind, start_s, until_s) = match window {
        TokensWindow::Range(range) => {
            return Ok(Chosen {
                kind: "range",
                range: Some(range),
                from_s: range.starts_at(now_s, offset_at),
                until_s: next_hour,
            });
        }
        TokensWindow::Between { since, until } => {
            // Before rounding: two instants in one hour would otherwise make a whole hour.
            if until.is_some_and(|until| until <= since) {
                return Err(ENDS_FIRST.to_string());
            }
            ("since", since, until.map_or(next_hour, ceil_hour))
        }
        TokensWindow::PlanWindow => {
            let reset = plan_reset().ok_or("no seven-day plan window is saved")?;
            if reset <= now_s {
                return Err(format!(
                    "the saved seven-day plan window reset at {reset}; it is renewed when \
                     Claude Code next reports it"
                ));
            }
            (
                "plan_window",
                reset.saturating_sub(WEEK_S),
                ceil_hour(reset),
            )
        }
    };
    let from_s = start_s / HOUR_S * HOUR_S;
    if until_s <= from_s {
        return Err(ENDS_FIRST.to_string());
    }
    // Hours from here on are never folded, whenever the history was last saved.
    let hourly_from = ceil_hour(now_s.saturating_sub(HOURLY_KEEP_S));
    if from_s < hourly_from {
        return Err(format!(
            "the window starts before the hourly token history, which begins at \
             {hourly_from}; use --range for longer"
        ));
    }
    Ok(Chosen {
        kind,
        range: None,
        from_s: Some(from_s),
        until_s,
    })
}

/// `s` rounded up to a whole hour; the last whole hour there is when that would overflow.
fn ceil_hour(s: u64) -> u64 {
    s.div_ceil(HOUR_S)
        .checked_mul(HOUR_S)
        .unwrap_or(s / HOUR_S * HOUR_S)
}

#[cfg(test)]
mod tests;
