//! The keeper's ledger of sent messages: one line each of whom, which and when, in the state
//! directory (docs/decisions/0032). Bounded as an event file is. A line means Claude Code
//! accepted the message for the target's inbox, not that it was delivered (0068).
//!
//! Must not know: Claude Code's hook JSON, or where the state directory is. It takes no
//! message text.

use std::io;
use std::path::Path;

use ccworld_json::write::quote;

use super::{open_append, rotate_if_full, write_line};
use crate::sys;

/// The ledger's name in the state directory.
pub const LEDGER: &str = "keeper-sent.jsonl";

/// Appends `{"target":..,"msg_id":..,"time":..}` to the ledger in `state_dir`, with `msg_id`
/// null when there is none and `time` in milliseconds since the epoch. A `reference`, the ref
/// that picked one of several sessions named `target`, goes in as `"ref"` after `target`, and
/// the key is left out without one (docs/decisions/0067).
///
/// `state_dir` must pass [`sys::ensure_private_dir`] for `uid`. The file is created with mode
/// 0600 and the line goes out in one `write`; a ledger past [`super::ROTATE_AT`] is first
/// renamed to `<name>.1`, replacing an older one.
pub fn append(
    state_dir: &Path,
    uid: u32,
    (target, reference): (&str, Option<&str>),
    msg_id: Option<&str>,
    time_ms: u64,
) -> io::Result<()> {
    sys::ensure_private_dir(state_dir, uid)?;
    let path = state_dir.join(LEDGER);
    let rotated = state_dir.join(format!("{LEDGER}.1"));
    let mut file = rotate_if_full(open_append(&path)?, &path, &rotated)?;
    let id = msg_id.map_or_else(|| "null".to_string(), quote);
    let reference = reference.map_or_else(String::new, |r| format!(",\"ref\":{}", quote(r)));
    let line = format!(
        "{{\"target\":{}{reference},\"msg_id\":{id},\"time\":{time_ms}}}\n",
        quote(target)
    );
    write_line(&mut file, &line)
}
