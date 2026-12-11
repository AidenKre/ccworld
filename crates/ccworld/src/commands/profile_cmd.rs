//! The resource profiler as `run_fleet` sees it: starting it for a run when it is asked for, and
//! ending it. Only `run_fleet` calls this, so the hook, the status line and the keeper's hooks
//! never start a profiler, whatever the environment says.
//!
//! Must not know: what a run file holds.

use super::{Ctx, program};
use crate::bench::gauge::Footprint;
use crate::debug::Guard as DebugGuard;
use crate::paths::Paths;
use crate::profile::{self, Guard, Reader, Settings};
use crate::sys::ensure_private_dir;

/// The environment variable that asks for a profile.
const VARIABLE: &str = "CCWORLD_PROFILE";

/// Starts the profiler when the flag or `CCWORLD_PROFILE` asks for one. `Ok(None)` when neither
/// does, and then nothing is made: no directory, no file, no thread. While a debug log runs
/// (`debug`) its busy time is read for every sample, so the log's cost can be told apart. An
/// `Err` is a reason to give before anything is drawn.
pub(super) fn start(
    ctx: &Ctx,
    paths: &Paths,
    flag: bool,
    debug: Option<&DebugGuard>,
) -> Result<Option<Guard>, String> {
    if !profile::wanted(flag, ctx.env.get(VARIABLE).map(String::as_str)) {
        return Ok(None);
    }
    let ps = program(&ctx.env, "ps");
    let Some(reader) = Reader::system(ctx.proc_exists, ps.as_deref()) else {
        return Err("ccworld: the profiler needs /proc or ps, and neither was found".to_string());
    };
    let dir = paths.profile_dir();
    let mut settings = Settings::new(dir.clone(), (ctx.now_ms)() / 1000, reader);
    settings.footprint = Footprint::system(ctx.proc_exists, program(&ctx.env, "footprint"));
    settings.log_busy_ns = debug.map(|guard| {
        let logger = guard.logger();
        Box::new(move || logger.busy_ns()) as Box<dyn Fn() -> u64 + Send>
    });
    ensure_private_dir(&dir, ctx.uid)
        .and_then(|()| profile::start(Some(settings)))
        .map_err(|e| format!("ccworld: the profiler cannot be started: {e}"))
}

/// Ends the profiler, if one runs: its last summary is written before this returns.
pub(super) fn end(guard: Option<Guard>) {
    drop(guard);
}
