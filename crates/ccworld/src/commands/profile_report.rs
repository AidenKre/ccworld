//! `profile report` and `profile clear` as the commands see them: the stored runs read, or
//! removed after asking. Nothing here starts a profiler or creates the profile directory.
//!
//! Must not know: what a run file holds.

use std::io::{BufRead, BufReader, Read};

use super::{Ctx, fail, say};
use crate::paths::Paths;
use crate::profile::{self, Select};

/// The longest answer read to the question of `clear`.
const MAX_ANSWER: u64 = 64;

/// Prints the report of the runs `select` picks, as JSON if asked; 0, also with no runs.
pub(super) fn report(ctx: &mut Ctx, select: Select, json: bool) -> u8 {
    let Some(paths) = Paths::from_env(&ctx.env) else {
        return fail(ctx, "ccworld: HOME is not set to an absolute path");
    };
    let now_s = (ctx.now_ms)() / 1000;
    match profile::build(&paths.profile_dir(), select, now_s) {
        None if json => say(ctx.stdout, r#"{"runs":0}"#),
        None => say(
            ctx.stdout,
            "ccworld: no profile runs; start one with --profile",
        ),
        Some(report) if json => say(ctx.stdout, &profile::json(&report)),
        Some(report) => say(ctx.stdout, profile::text(&report).trim_end()),
    }
    0
}

/// Says what would be deleted and, unless `yes`, asks on standard input; anything but `y` or
/// `yes` leaves the runs alone. Only files named like run files are deleted.
pub(super) fn clear(ctx: &mut Ctx, yes: bool) -> u8 {
    let Some(paths) = Paths::from_env(&ctx.env) else {
        return fail(ctx, "ccworld: HOME is not set to an absolute path");
    };
    let doomed = profile::doomed(&paths.profile_dir());
    if doomed.files.is_empty() {
        say(ctx.stdout, "ccworld: no profile runs to delete");
        return 0;
    }
    let what = format!(
        "{} profile run{}, {} bytes",
        doomed.files.len(),
        if doomed.files.len() == 1 { "" } else { "s" },
        doomed.bytes
    );
    say(ctx.stdout, &format!("This deletes {what}."));
    if !yes && !confirmed(ctx) {
        say(ctx.stdout, "Nothing deleted.");
        return 0;
    }
    let removed = profile::remove(&doomed);
    say(
        ctx.stdout,
        &format!("Deleted {removed} of {} runs.", doomed.files.len()),
    );
    0
}

/// Asks "Delete them?" and reads one line of the answer.
fn confirmed(ctx: &mut Ctx) -> bool {
    say(ctx.stdout, "Delete them? [y/N]");
    let mut answer = String::new();
    let read = BufReader::new((&mut *ctx.stdin).take(MAX_ANSWER)).read_line(&mut answer);
    // A line longer than the cap is cut: its first word is not the whole answer.
    let whole = answer.ends_with('\n') || u64::try_from(answer.len()).is_ok_and(|n| n < MAX_ANSWER);
    read.is_ok() && whole && matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}
