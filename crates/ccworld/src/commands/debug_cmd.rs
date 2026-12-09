//! The debug log as the commands see it: starting it for a run, ending it, and the two
//! commands that read it back.
//!
//! Must not know: what the log holds beyond the events `run_fleet` writes itself.

use std::io;
use std::path::Path;

use ccworld_term::Terminal;

use super::{Ctx, fail, say};
use crate::debug::{self, Guard, Level, Settings, field, redact::tilde};
use crate::paths::Paths;
use crate::sys::ensure_private_dir;

/// The environment variable that asks for a debug log.
const VARIABLE: &str = "CCWORLD_DEBUG";

/// Starts the debug log when the flag or `CCWORLD_DEBUG` asks for one. `Ok(None)` when neither
/// does, and then nothing is made. An `Err` is a reason to give before anything is drawn.
pub(super) fn start(ctx: &Ctx, paths: &Paths, flag: bool) -> Result<Option<Guard>, String> {
    let variable = ctx.env.get(VARIABLE).map(String::as_str);
    let Some(level) = debug::level_from(flag, variable) else {
        return Ok(None);
    };
    let dir = paths.debug_dir();
    let home = paths.home.to_string_lossy().into_owned();
    let settings = Settings::new(dir.clone(), level, (ctx.now_ms)() / 1000, home);
    ensure_private_dir(&dir, ctx.uid)
        .and_then(|()| debug::start(Some(settings)))
        .map_err(|e| format!("ccworld: the debug log cannot be started: {e}"))
}

/// Writes the `startup` event: what ran, and where.
pub(super) fn startup(guard: &Guard, paths: &Paths, term: &dyn Terminal, level: Level) {
    let home = paths.home.to_string_lossy();
    let shown = |dir: &Path| tilde(&dir.to_string_lossy(), &home);
    let (cols, rows) = term.size();
    guard.log(
        Level::Info,
        "app",
        "startup",
        vec![
            field("version", env!("CARGO_PKG_VERSION")),
            field("pid", u64::from(std::process::id())),
            field("level", level.name()),
            field("cols", u64::from(cols)),
            field("rows", u64::from(rows)),
            field("text_scale", term.caps().text_scale),
            field("state_dir", shown(&paths.state_dir)),
            field("config_dir", shown(&paths.config_dir)),
            field("claude_dir", shown(&paths.claude_dir)),
        ],
    );
}

/// Writes the `quit` event and ends the log, which must be done before a signal ends the
/// process.
pub(super) fn end(guard: Option<Guard>, reason: &str) {
    if let Some(guard) = guard {
        guard.finish(reason);
    }
}

/// Why a run ended, in words.
pub(super) fn quit_reason(result: &io::Result<()>, signalled: Option<i32>) -> String {
    match (result, signalled) {
        (Err(e), _) => format!("error: {e}"),
        (Ok(()), Some(signo)) => format!("signal {signo}"),
        (Ok(()), None) => "quit key".to_string(),
    }
}

/// Prints where the debug log is kept.
pub(super) fn path(ctx: &mut Ctx) -> u8 {
    let Some(paths) = Paths::from_env(&ctx.env) else {
        return fail(ctx, "ccworld: HOME is not set to an absolute path");
    };
    say(ctx.stdout, &debug::path_report(&paths.debug_dir()));
    0
}

/// Prints the last `lines` lines of the debug log, readable.
pub(super) fn tail(ctx: &mut Ctx, lines: u32) -> u8 {
    let Some(paths) = Paths::from_env(&ctx.env) else {
        return fail(ctx, "ccworld: HOME is not set to an absolute path");
    };
    let shown = debug::tail(&paths.debug_dir(), lines as usize);
    if shown.is_empty() {
        say(ctx.stdout, "no debug log yet: start ccworld with --debug");
    }
    for line in shown {
        say(ctx.stdout, &line);
    }
    0
}
