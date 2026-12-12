//! `telemetry serve` as the commands see it: bind a port on this machine, say what to put in
//! Claude Code's settings, and file what arrives until the process is ended
//! (docs/decisions/0121).
//!
//! Nothing outside the state directory is written, and Claude Code's settings are only named.
//!
//! Must not know: how a request is read, or what an event holds.

use std::net::{Ipv4Addr, TcpListener};

use super::{Ctx, fail, say};
use crate::claude::telemetry::{self, Limits, Store, env_lines};
use crate::paths::Paths;

/// Listens on `port` of 127.0.0.1 and serves until the process is ended by a signal; the exit
/// status is only ever that of a failure to start.
pub(super) fn serve(ctx: &mut Ctx, port: u16) -> u8 {
    match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
        Ok(listener) => run(ctx, &listener, usize::MAX),
        Err(e) => fail(
            ctx,
            &format!("ccworld: cannot listen on 127.0.0.1:{port}: {e}"),
        ),
    }
}

/// Opens the file, prints the settings for the port `listener` is bound to, and serves
/// `connections` connections.
pub(super) fn run(ctx: &mut Ctx, listener: &TcpListener, connections: usize) -> u8 {
    let Some(paths) = Paths::from_env(&ctx.env) else {
        return fail(ctx, "ccworld: HOME is not set to an absolute path");
    };
    let dir = paths.telemetry_dir();
    let mut store = match Store::open(&dir, ctx.uid) {
        Ok(store) => store,
        Err(e) => {
            return fail(
                ctx,
                &format!("ccworld: will not use its telemetry directory: {e}"),
            );
        }
    };
    let port = listener.local_addr().map_or(0, |a| a.port());
    say(
        ctx.stdout,
        &format!(
            "ccworld: listening on 127.0.0.1:{port}, writing {}\n\
             Put these in the \"env\" block of ~/.claude/settings.json as \"NAME\": \"value\" pairs \
             (project settings do not count), or export them before starting claude, then start \
             a new session:",
            dir.join(telemetry::store::FILE).display()
        ),
    );
    for line in env_lines(port) {
        say(ctx.stdout, &line);
    }
    // The lines must reach a pipe before the first connection is waited for.
    ctx.stdout.flush().ok();
    telemetry::serve(listener, &mut store, &Limits::STANDARD, connections);
    0
}
