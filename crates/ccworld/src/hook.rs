//! The `hook` subcommand: turns one Claude Code hook call into one event line, and on a
//! fresh session start prunes old files so the state directory stays bounded. [`keeper`] is
//! what the keeper's own hooks do.
//!
//! Must not know: terminal bytes, where the state directory is, the real clock.

pub mod keeper;

use std::collections::BTreeSet;
use std::io::{self, Read};
use std::path::Path;

use crate::claude::hook_input::{event_from_hook_json, is_json, scan_agent_id, scan_header};
use crate::claude::sessions::session_ids;
use crate::events::name::HookEvent;
use crate::events::reader::{PruneRule, prune_dir};
use crate::events::{self, EventLine};
use crate::sys;

/// A payload longer than this many bytes is not parsed; only its header is scanned.
pub const MAX_INPUT: u64 = 16 * 1024 * 1024;

/// The most bytes read from stdin. Claude Code writes the whole payload before it reads the
/// exit status, so stopping early would hand it a broken pipe.
pub const MAX_DRAIN: u64 = 64 * 1024 * 1024;

/// Files in `events/` and `statusline/` untouched for longer than this are pruned.
pub const PRUNE_AGE_MS: u64 = 7 * 24 * 3600 * 1000;

/// The hook prunes the files of a session that still has a session file only past this age,
/// so a crashed session whose file lingers cannot keep them for ever. A snapshot usually goes
/// sooner: every status line write deletes snapshots older than 24 hours and keeps at most 256.
pub const LIVE_PRUNE_AGE_MS: u64 = 30 * 24 * 3600 * 1000;

/// The most files one prune stats or deletes, per directory.
pub const PRUNE_MAX_ENTRIES: usize = 256;

/// How much of a payload the parser cannot read (oversized, or nested too deep) is scanned for
/// its header.
const HEADER_SCAN: usize = 64 * 1024;

/// Where the hook writes, and the user that must own those directories.
pub struct HookDirs<'a> {
    /// The event files' directory, `$STATE/events`.
    pub events: &'a Path,
    /// The status line snapshots' directory, `$STATE/statusline`.
    pub statusline: &'a Path,
    /// Claude Code's session files' directory, `<claude>/sessions`.
    pub sessions: &'a Path,
    /// The uid that must own both directories.
    pub uid: u32,
}

/// Reads one hook payload from `stdin` and appends its event line, stamped `now_ms`, to the
/// session's file in `dirs.events`.
///
/// Never fails and never prints: a payload that cannot be read or parsed, or has no valid
/// session id, writes nothing, and a write error is dropped. Stdin is read to its end, up to
/// [`MAX_DRAIN`] bytes. A payload over [`MAX_INPUT`], or one at most that long which is not
/// parseable JSON, is written without detail when its first 64 KiB name the event and session
/// ([`scan_header`]), keeping its agent id ([`scan_agent_id`]). Valid JSON that fails
/// validation writes nothing. A `SessionStart` from
/// `startup` first prunes `dirs.events` and `dirs.statusline` of other sessions' files older
/// than [`PRUNE_AGE_MS`], or [`LIVE_PRUNE_AGE_MS`] for a session `dirs.sessions` still has a
/// file of, touching at most [`PRUNE_MAX_ENTRIES`] files in each from an offset taken from
/// `now_ms`. When `dirs.sessions` cannot be read, nothing is pruned. The status line deletes
/// snapshots sooner on its own (see [`crate::statusline`]).
pub fn run_hook(stdin: &mut dyn Read, dirs: &HookDirs, now_ms: u64) {
    let Some(event) = read_event(stdin, now_ms) else {
        return;
    };
    if event.event == HookEvent::SessionStart && event.source.as_deref() == Some("startup") {
        prune(dirs, &event.session_id, now_ms);
    }
    // The hook has nowhere to report a failure: stdout is Claude Code's, and an exit status
    // other than 0 would show up in the user's session.
    match events::append(dirs.events, dirs.uid, &event) {
        Ok(()) | Err(_) => {}
    }
}

/// Reads and drains `stdin`, then turns what it held into an event line.
fn read_event(stdin: &mut dyn Read, now_ms: u64) -> Option<EventLine> {
    let mut buf = Vec::new();
    let read = stdin.take(MAX_INPUT + 1).read_to_end(&mut buf);
    if buf.len() as u64 <= MAX_INPUT {
        read.ok()?;
        // A body the parser refuses (nested past its depth limit, say) still names its event;
        // dropping it would lose a PostToolUse that clears a block.
        let text = String::from_utf8_lossy(&buf);
        // Only a parser refusal falls back: valid JSON the validation rejected must write
        // nothing, or a nested `session_id` could stand in for the refused top-level one.
        return if is_json(&text) {
            event_from_hook_json(&text, now_ms)
        } else {
            header_event(&buf, now_ms)
        };
    }
    let rest = MAX_DRAIN - buf.len() as u64;
    // Only the drain matters here, not how many bytes it threw away or why it stopped.
    match io::copy(&mut stdin.take(rest), &mut io::sink()) {
        Ok(_) | Err(_) => {}
    }
    header_event(&buf, now_ms)
}

/// An event line holding only what the first [`HEADER_SCAN`] bytes of `buf` name.
fn header_event(buf: &[u8], now_ms: u64) -> Option<EventLine> {
    let buf = buf.get(..HEADER_SCAN.min(buf.len()))?;
    let (event, session_id) = scan_header(buf)?;
    Some(EventLine {
        ts_ms: now_ms,
        event: event.as_str().into(),
        session_id,
        agent_id: scan_agent_id(buf),
        ..EventLine::default()
    })
}

/// Deletes old files of sessions other than `own` from both directories, after checking each
/// is private to `dirs.uid`; a directory that fails is left alone.
fn prune(dirs: &HookDirs, own: &str, now_ms: u64) {
    // Without the session files nothing tells a live session's files from a dead one's, and
    // deleting a blocked session's events would show it in the wrong state.
    let Ok(live) = session_ids(dirs.sessions) else {
        return;
    };
    let keep = BTreeSet::from([own.to_string()]);
    let rule = PruneRule {
        keep: &keep,
        max_age_ms: PRUNE_AGE_MS,
        live: &live,
        live_max_age_ms: LIVE_PRUNE_AGE_MS,
        max_entries: PRUNE_MAX_ENTRIES,
    };
    for dir in [dirs.events, dirs.statusline] {
        if sys::ensure_private_dir(dir, dirs.uid).is_ok() {
            // A failed listing leaves the files for the next session start.
            match prune_dir(dir, &rule, now_ms, now_ms) {
                Ok(_) | Err(_) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
