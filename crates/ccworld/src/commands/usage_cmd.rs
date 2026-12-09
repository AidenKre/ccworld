//! `usage --json` as the commands see it: the saved plan usage as one line, read without
//! writing anything.
//!
//! Must not know: how snapshots are written or chosen; that is `statusline`'s.

use super::{Ctx, say};
use crate::paths::Paths;
use crate::statusline::usage_report;
use crate::sys::ensure_private_dir;

/// Prints the saved plan usage as one line of JSON; always 0, `{}` when there is nothing
/// usable to read. Nothing is created: a script polls this, and a failure would only make it
/// guess at what `{}` already says. A state directory that is refused also gets one line on
/// standard error, the only way for the script to tell that from no data.
pub(super) fn plan_usage(ctx: &mut Ctx) -> u8 {
    let now_ms = (ctx.now_ms)();
    let mut line = "{}".to_string();
    // A missing directory has nothing in it, and checking it would make it.
    if let Some(paths) =
        Paths::from_env(&ctx.env).filter(|p| std::fs::symlink_metadata(&p.state_dir).is_ok())
    {
        if ensure_private_dir(&paths.state_dir, ctx.uid).is_ok() {
            line = usage_report(&paths.statusline_dir(), now_ms);
        } else {
            say(
                ctx.stderr,
                "ccworld: state directory is not private to you; plan usage not read",
            );
        }
    }
    say(ctx.stdout, &line);
    0
}
