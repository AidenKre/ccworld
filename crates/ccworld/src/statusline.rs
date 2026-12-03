//! The `statusline` subcommand: a transparent wrapper around the user's own status line
//! command that saves the plan usage Claude Code reports, and the reader of what it saved.
//!
//! Must not know: terminal bytes.

use crate::claude::statusline_input::{StatuslineSnapshot, snapshot_from_json};
use crate::events::valid_session_id;
use crate::model::types::{Usage, UsageWindow};
use crate::sys;
use ccworld_json::write::quote;
use ccworld_json::{Value, parse};
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::time::Duration;
use std::{fmt, fs};

/// The most a snapshot file may hold.
pub const MAX_SNAPSHOT: u64 = 64 * 1024;

/// How many snapshot files one scan looks at.
const MAX_FILES: usize = 256;

/// Stands in for "no deadline" on the user's command: a status line that runs this long is
/// stuck, and `run_with_deadline` has no unbounded form.
const ORIGINAL_DEADLINE: Duration = Duration::from_secs(600);

/// The user's own status line command and the shell that runs it.
pub struct Original<'a> {
    /// The command text, passed to `<shell> -c`.
    pub command: &'a str,
    /// The shell, `sh` unless told otherwise.
    pub shell: &'a str,
}

fn window_json(w: &UsageWindow) -> String {
    format!("{{\"pct\":{},\"resets_at\":{}}}", w.used_pct, w.resets_at_s)
}

/// The one-line JSON stored for `s`; windows that are absent are left out.
pub fn encode_snapshot(s: &StatuslineSnapshot) -> String {
    let mut out = format!(
        "{{\"v\":1,\"ts\":{},\"session\":{}",
        s.ts_ms,
        quote(&s.session_id)
    );
    for (key, w) in [
        ("five_hour", &s.usage.five_hour),
        ("seven_day", &s.usage.seven_day),
    ] {
        if let Some(w) = w {
            // Writing to a String cannot fail.
            fmt::Write::write_fmt(&mut out, format_args!(",\"{key}\":{}", window_json(w))).ok();
        }
    }
    out.push('}');
    out
}

fn decode_window(v: Option<&Value>) -> Option<UsageWindow> {
    let v = v?;
    Some(UsageWindow {
        used_pct: u32::try_from(v.get("pct")?.as_u64()?).ok()?,
        resets_at_s: v.get("resets_at")?.as_u64()?,
    })
}

/// Reads what [`encode_snapshot`] wrote; `None` for anything else, including another version.
pub fn decode_snapshot(text: &str) -> Option<StatuslineSnapshot> {
    let root = parse(text).ok()?;
    if root.get("v")?.as_u64()? != 1 {
        return None;
    }
    let session_id = root.get("session")?.as_str()?;
    if !valid_session_id(session_id) {
        return None;
    }
    Some(StatuslineSnapshot {
        session_id: session_id.to_string(),
        ts_ms: root.get("ts")?.as_u64()?,
        usage: Usage {
            five_hour: decode_window(root.get("five_hour")),
            seven_day: decode_window(root.get("seven_day")),
        },
    })
}

/// Saves `s` as `<dir>/<session>.json` (mode 0600) in a private `dir`, replacing the
/// session's older snapshot whole.
pub fn write_snapshot(dir: &Path, uid: u32, s: &StatuslineSnapshot) -> io::Result<()> {
    if !valid_session_id(&s.session_id) {
        return Err(ErrorKind::InvalidInput.into());
    }
    sys::ensure_private_dir(dir, uid)?;
    let path = dir.join(format!("{}.json", s.session_id));
    sys::write_atomic(&path, encode_snapshot(s).as_bytes(), 0o600)
}

/// The usage of the snapshot with the newest timestamp in `dir`, with that timestamp.
///
/// Damaged files, files that are not regular and files over [`MAX_SNAPSHOT`] are skipped.
pub fn latest_usage(dir: &Path) -> Option<(Usage, u64)> {
    let mut best: Option<StatuslineSnapshot> = None;
    for entry in fs::read_dir(dir).ok()?.take(MAX_FILES).flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let Ok(Some(text)) = sys::read_capped(&path, MAX_SNAPSHOT) else {
            continue;
        };
        if let Some(s) = decode_snapshot(&text)
            && best.as_ref().is_none_or(|b| s.ts_ms > b.ts_ms)
        {
            best = Some(s);
        }
    }
    best.map(|s| (s.usage, s.ts_ms))
}

/// Saves the usage in `stdin`, then runs the user's status line command on the same input and
/// writes its output to `out`. Returns the command's exit code.
///
/// A failure to save is ignored: the user's status line comes first. With no `original`
/// nothing is written and the code is 0; if the command cannot be started or is ended by a
/// signal, nothing is written and the code is 1.
pub fn run_statusline(
    stdin: &[u8],
    original: Option<Original>,
    dir: &Path,
    uid: u32,
    now_ms: u64,
    out: &mut dyn Write,
) -> i32 {
    if let Some(snap) = std::str::from_utf8(stdin)
        .ok()
        .and_then(|t| snapshot_from_json(t, now_ms))
    {
        write_snapshot(dir, uid, &snap).ok();
    }
    let Some(original) = original else {
        return 0;
    };
    let args = ["-c", original.command];
    match sys::run_with_deadline(original.shell, &args, Some(stdin), ORIGINAL_DEADLINE) {
        Ok(done) => {
            out.write_all(&done.stdout).ok();
            done.status.unwrap_or(1)
        }
        Err(_) => 1,
    }
}

#[cfg(test)]
mod tests;
