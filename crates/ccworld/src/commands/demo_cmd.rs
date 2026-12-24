//! `ccworld demo`: opens the terminal for the demo and gives it back.
//!
//! Must not know: paths, the state directory or Claude's files.

use std::collections::BTreeMap;

use ccworld_term::{NO_REMOTE, OpenArgs};

use super::{Ctx, fail, program, say, status, usage};
use crate::app::run::demo::run;
use crate::clock::{Offsets, system_date};

/// Plays the demo until the person quits or a signal arrives; without a terminal, says so and
/// prints the usage text, as a run does.
pub(super) fn demo(ctx: &mut Ctx) -> u8 {
    if !(ctx.stdin_tty && ctx.stdout_tty) {
        say(
            ctx.stderr,
            "ccworld demo needs a terminal on standard input and standard output",
        );
        return usage(ctx);
    }
    // All the terminal is told: where `stty` is, and that there is no socket to look for.
    let mut env = BTreeMap::from([(NO_REMOTE.0.to_string(), NO_REMOTE.1.to_string())]);
    env.extend(
        ctx.env
            .get_key_value("PATH")
            .map(|(k, v)| (k.clone(), v.clone())),
    );
    let args = OpenArgs {
        env: &env,
        own_uid: ctx.uid,
        stdin_tty: ctx.stdin_tty,
        stdout_tty: ctx.stdout_tty,
    };
    let mut term = match (ctx.open)(&args) {
        Ok(term) => term,
        Err(e) => return fail(ctx, &format!("ccworld: {e}")),
    };
    let path = program(&ctx.env, "date");
    let date = move |args: &[&str]| system_date(path.as_deref(), args);
    let offset_s = Offsets::new().current((ctx.now_ms)() / 1000, &date);
    let result = run(term.as_mut(), ctx.now_ms, offset_s, None);
    let signalled = term.signalled();
    // The terminal goes back before anything is written to standard error.
    drop(term);
    match result {
        Err(e) => fail(ctx, &format!("ccworld: {e}")),
        Ok(()) => signalled.map_or(0, |signo| {
            (ctx.end_by_signal)(signo);
            status(128 + signo)
        }),
    }
}
