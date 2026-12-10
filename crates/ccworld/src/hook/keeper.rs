//! The keeper's three hooks (docs/decisions/0032): the shell commands that fill their slots,
//! and what each does with one payload.
//!
//! Must not know: terminal bytes, where the state directory is, the real clock, or how the
//! process table is read. Nothing here stores a message's text, and nothing answers `deny`.

use std::io::Read;
use std::path::Path;

use super::MAX_INPUT;
use crate::app::sources::Probe;
use crate::claude::keeper_hook::{self, ALLOW};
use crate::claude::settings::{shell_quote, valid_exe};
use crate::claude::settings_gen::HookCommands;
use crate::claude::settings_gen::run_record::{Starts, approval_saved};
use crate::clock::DateFn;
use crate::events::ledger;
use crate::paths::Paths;
use crate::sys::ensure_private_dir;

/// The hook commands for a keeper started in `directory` by the ccworld at `exe`. The error
/// is a plain reason: `exe` cannot go into a command ([`valid_exe`]), or `directory` is not
/// an absolute path in UTF-8.
pub fn commands(exe: &Path, directory: &Path) -> Result<HookCommands, String> {
    let exe = shell_quote(valid_exe(exe)?);
    let directory = directory
        .to_str()
        .filter(|_| directory.is_absolute())
        .ok_or("the keeper's directory is not an absolute path in UTF-8")?;
    Ok(HookCommands {
        approval: format!("{exe} keeper-hook approval {}", shell_quote(directory)),
        status: format!("{exe} keeper-hook status {}", shell_quote(directory)),
        send_record: format!("{exe} keeper-hook sent"),
    })
}

/// The `PermissionRequest` hook of a keeper started in `directory`: [`ALLOW`] if the payload
/// on `stdin` is a `SendMessage` and the saved approval counts ([`approval_saved`]), else
/// `None`, which leaves Claude Code's own prompt up.
///
/// `None` too for a payload that cannot be read or is over [`MAX_INPUT`], a relative
/// `directory`, and a state directory that is not private to `uid`.
#[must_use]
pub fn approval(
    stdin: &mut dyn Read,
    state_dir: &Path,
    uid: u32,
    directory: &Path,
    now_ms: u64,
    probe: Starts,
) -> Option<&'static str> {
    let allowed = keeper_hook::is_send(&payload(stdin)?)
        && directory.is_absolute()
        && ensure_private_dir(state_dir, uid).is_ok()
        && approval_saved(state_dir, directory, now_ms, probe);
    allowed.then_some(ALLOW)
}

/// The `UserPromptSubmit` hook: the line `ccworld status --json` would print, as context. A
/// status that cannot be had is said so, with its reason, so that an earlier picture is not
/// taken for the present one.
///
/// The token usage summary of a keeper started in `directory` is refreshed first
/// ([`usage::refresh`]), with the session the payload on `stdin` comes from marked as the
/// keeper, and when it was written the context ends with a sentence naming its file. A hook
/// given no `directory` writes none. `date` gives the time zone.
#[must_use]
pub fn status(
    stdin: &mut dyn Read,
    paths: &Paths,
    uid: u32,
    directory: Option<&Path>,
    probe: Probe,
    now_ms: u64,
    date: &DateFn,
) -> String {
    let mut text = crate::status::report(paths, uid, probe, now_ms)
        .unwrap_or_else(|reason| format!("ccworld status is unavailable: {reason}"));
    let keeper = payload(stdin).and_then(|text| keeper_hook::session_id(&text));
    let note = directory
        .and_then(|directory| {
            usage::refresh(paths, uid, directory, keeper.as_deref(), now_ms, date)
        })
        .and_then(|file| keeper_hook::usage_note(&file));
    if let Some(note) = note {
        text.push('\n');
        text.push_str(&note);
    }
    keeper_hook::prompt_context(&text)
}

/// The `PostToolUse` hook: adds the send the payload on `stdin` describes to the ledger,
/// stamped `now_ms`. A payload that describes none writes nothing, and a write error is
/// dropped.
pub fn record_send(stdin: &mut dyn Read, state_dir: &Path, uid: u32, now_ms: u64) {
    let Some(send) = payload(stdin).and_then(|text| keeper_hook::sent(&text)) else {
        return;
    };
    // The hook has nowhere to report a failure without disturbing the keeper's session.
    let to = (send.target.as_str(), send.reference.as_deref());
    match ledger::append(state_dir, uid, to, send.msg_id.as_deref(), now_ms) {
        Ok(()) | Err(_) => {}
    }
}

/// The payload as text, if it is UTF-8 of at most [`MAX_INPUT`] bytes. A longer one is not
/// read to its end; the caller drains what is left.
fn payload(stdin: &mut dyn Read) -> Option<String> {
    let mut bytes = Vec::new();
    stdin.take(MAX_INPUT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_INPUT {
        return None;
    }
    String::from_utf8(bytes).ok()
}

pub mod usage;

#[cfg(test)]
mod tests;
