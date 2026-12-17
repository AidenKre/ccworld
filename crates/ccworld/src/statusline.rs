//! The `statusline` subcommand: a transparent wrapper around the user's own status line
//! command that saves the plan usage Claude Code reports, and the reader of what it saved.
//!
//! Must not know: terminal bytes.

use crate::claude::statusline_input::{StatuslineSnapshot, snapshot_from_json};
use crate::clock::plausible_epoch_s;
use crate::events::valid_session_id;
use crate::model::types::{Usage, UsageWindow};
use crate::sys;
use ccworld_json::write::quote;
use ccworld_json::{Value, parse};
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};
use std::{fmt, fs};

/// The most a snapshot file may hold.
pub const MAX_SNAPSHOT: u64 = 64 * 1024;

/// How many snapshot files one scan looks at.
const MAX_SCAN: usize = 1024;

/// How many snapshot files a write leaves behind, the newest by modification time.
const MAX_KEPT: usize = 256;

/// How old a snapshot may be, by its modification time, before a write deletes it.
const MAX_AGE_MS: u64 = 24 * 60 * 60 * 1000;

/// How long the user's command may run. Claude Code refreshes the status line often and may
/// kill the wrapper when a run is slow, so a slow command must not pile up behind it. Real
/// timing is checked by hand (task 60).
const ORIGINAL_DEADLINE: Duration = Duration::from_secs(5);

/// The user's own status line command and the shell that runs it.
pub struct Original<'a> {
    /// The command text, passed to `<shell> -c`.
    pub command: &'a str,
    /// The shell by absolute path, or `None` when none was found, and then the command
    /// cannot be started.
    pub shell: Option<&'a Path>,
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
        resets_at_s: v.get("resets_at")?.as_u64().and_then(plausible_epoch_s)?,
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
/// session's older snapshot whole, then deletes snapshots older than 24 hours (judged against
/// `s.ts_ms`) and all but the newest 256.
pub fn write_snapshot(dir: &Path, uid: u32, s: &StatuslineSnapshot) -> io::Result<()> {
    if !valid_session_id(&s.session_id) {
        return Err(ErrorKind::InvalidInput.into());
    }
    sys::ensure_private_dir(dir, uid)?;
    let path = dir.join(format!("{}.json", s.session_id));
    // A snapshot is rewritten on every refresh and the next one replaces it, so it is not synced.
    sys::write_atomic_unsynced(&path, encode_snapshot(s).as_bytes(), 0o600)?;
    prune(dir, &path, s.ts_ms);
    Ok(())
}

/// Deletes the stale and surplus snapshots in `dir`, never `keep`. Errors are ignored: a file
/// that stays is only clutter.
fn prune(dir: &Path, keep: &Path, now_ms: u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files = Vec::new();
    for entry in entries.take(MAX_SCAN).flatten() {
        let path = entry.path();
        if path == keep || path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        if now_ms.saturating_sub(mtime_ms) > MAX_AGE_MS {
            fs::remove_file(&path).ok();
        } else {
            files.push((mtime_ms, path));
        }
    }
    files.sort();
    let surplus = files.len().saturating_sub(MAX_KEPT - 1);
    for (_, path) in files.into_iter().take(surplus) {
        fs::remove_file(path).ok();
    }
}

/// The plan usage in `dir` and when it was read: the windows of the snapshot with the newest
/// timestamp that has a rate-limit window (the greater session id wins a tie), each given the
/// freshest reading of that window in any snapshot: a later reset time, then the higher
/// percentage, then the later file. Windows are told apart by their exact reset time, which is
/// the API's own epoch second and the same in every session for one window. The timestamp is
/// the oldest of the readings kept. Limits are account-wide and a session reports them only
/// after its first reply, so a newer snapshot without windows must not hide an older one with
/// them, and a window the newest snapshot lacks is not taken from another. When no snapshot has
/// a window, the newest one is returned.
///
/// Damaged files, files that are not regular and files over [`MAX_SNAPSHOT`] are skipped.
pub fn latest_usage(dir: &Path) -> Option<(Usage, u64)> {
    latest_usage_seen(dir, &mut Seen::default())
}

/// [`latest_usage`] that reads again only the files of `seen` whose stat changed.
pub fn latest_usage_seen(dir: &Path, seen: &mut Seen) -> Option<(Usage, u64)> {
    latest_with(
        dir,
        |u| u.five_hour.is_some() || u.seven_day.is_some(),
        seen,
    )
}

/// The seven-day window of the snapshot with the newest timestamp in `dir` that has one, as
/// [`latest_usage`] ranks them: a newer snapshot with only a five-hour window does not hide
/// it. `None` when no snapshot has one.
pub fn latest_seven_day(dir: &Path) -> Option<UsageWindow> {
    latest_with(dir, |u| u.seven_day.is_some(), &mut Seen::default())
        .and_then(|(usage, _)| usage.seven_day)
}

/// One window as one snapshot read it, with the time of that snapshot.
type Reading = (UsageWindow, u64);

/// Whether `new` is a fresher reading of a window than `old`. A snapshot's timestamp is when
/// its session last refreshed, not when it last heard from the plan: an idle session keeps
/// rewriting the number of its last reply, so the newest file can hold the oldest reading. The
/// window itself orders readings. A later reset time is a newer window; within one window the
/// percentage never falls, so the higher one is the later; only a tie goes to the later file.
fn fresher(new: &Reading, old: &Reading) -> bool {
    let rank = |r: &Reading| (r.0.resets_at_s, r.0.used_pct, r.1);
    rank(new) > rank(old)
}

/// Keeps in `slot` the fresher of its reading and `window` read at `ts_ms`.
fn keep_fresher(slot: &mut Option<Reading>, window: Option<&UsageWindow>, ts_ms: u64) {
    if let Some(w) = window {
        let new = (w.clone(), ts_ms);
        if slot.as_ref().is_none_or(|old| fresher(&new, old)) {
            *slot = Some(new);
        }
    }
}

/// The usage and timestamp of the newest snapshot in `dir` for which `has` holds, or of the
/// newest one when it holds for none, with each of its windows replaced by the freshest reading
/// of that window in `dir`; the greater session id wins a tie.
fn latest_with(dir: &Path, has: fn(&Usage) -> bool, seen: &mut Seen) -> Option<(Usage, u64)> {
    let rank = |s: &StatuslineSnapshot| (has(&s.usage), s.ts_ms, s.session_id.clone());
    let mut best: Option<StatuslineSnapshot> = None;
    let mut five_hour = None;
    let mut seven_day = None;
    let mut scan = seen.start();
    for entry in fs::read_dir(dir).ok()?.take(MAX_SCAN).flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        if let Some(s) = scan.snapshot(path) {
            keep_fresher(&mut five_hour, s.usage.five_hour.as_ref(), s.ts_ms);
            keep_fresher(&mut seven_day, s.usage.seven_day.as_ref(), s.ts_ms);
            if best.as_ref().is_none_or(|b| rank(s) > rank(b)) {
                best = Some(s.clone());
            }
        }
    }
    scan.finish();
    let best = best?;
    let mut usage = best.usage;
    let mut read_at: Option<u64> = None;
    for (slot, fresh) in [
        (&mut usage.five_hour, five_hour),
        (&mut usage.seven_day, seven_day),
    ] {
        if slot.is_some()
            && let Some((window, ts_ms)) = fresh
        {
            *slot = Some(window);
            read_at = Some(read_at.map_or(ts_ms, |t| t.min(ts_ms)));
        }
    }
    Some((usage, read_at.unwrap_or(best.ts_ms)))
}

/// The object `usage --json` prints, as one line without its newline: the windows of
/// [`latest_usage`] in `dir` that have one (`five_hour`, `seven_day`, each with
/// `used_percentage` and `resets_at`) and `age_ms`, how long before `now_ms` the snapshot was
/// taken. `{}` when no snapshot is saved or none has a window: there is then nothing to act on.
///
/// Reads only. The windows are as saved, even one whose reset time has passed; the age and the
/// reset time let the reader judge that. `age_ms` is that of the oldest reading kept.
pub fn usage_report(dir: &Path, now_ms: u64) -> String {
    let member = |key: &str, value: Value| (key.to_string(), value);
    let window = |key: &str, w: &Option<UsageWindow>| {
        w.as_ref().map(|w| {
            let fields = vec![
                member("used_percentage", u64::from(w.used_pct).into()),
                member("resets_at", w.resets_at_s.into()),
            ];
            member(key, Value::Object(fields))
        })
    };
    let mut members = Vec::new();
    if let Some((usage, ts_ms)) = latest_usage(dir) {
        members.extend(window("five_hour", &usage.five_hour));
        members.extend(window("seven_day", &usage.seven_day));
        if !members.is_empty() {
            members.push(member("age_ms", now_ms.saturating_sub(ts_ms).into()));
        }
    }
    Value::Object(members).to_compact()
}

/// Saves the usage in `stdin`, then runs the user's status line command on the same input and
/// writes its output to `out`. Returns the command's exit code.
///
/// With no `dir` nothing is saved. A failure to save is ignored: the user's status line comes
/// first. With no `original`
/// nothing is written and the code is 0; if the command cannot be started or is ended by a
/// signal, nothing is written and the code is 1.
pub fn run_statusline(
    stdin: &[u8],
    original: Option<Original>,
    dir: Option<&Path>,
    uid: u32,
    now_ms: u64,
    out: &mut dyn Write,
) -> i32 {
    run_with(stdin, original, dir, uid, now_ms, out, ORIGINAL_DEADLINE)
}

/// [`run_statusline`] with the deadline for the user's command given.
fn run_with(
    stdin: &[u8],
    original: Option<Original>,
    dir: Option<&Path>,
    uid: u32,
    now_ms: u64,
    out: &mut dyn Write,
    deadline: Duration,
) -> i32 {
    let snapshot = std::str::from_utf8(stdin)
        .ok()
        .and_then(|t| snapshot_from_json(t, now_ms));
    if let (Some(dir), Some(snap)) = (dir, snapshot) {
        write_snapshot(dir, uid, &snap).ok();
    }
    let Some(original) = original else {
        return 0;
    };
    let Some(shell) = original.shell else {
        return 1;
    };
    let args = ["-c", original.command];
    match sys::run_with_deadline(&shell.to_string_lossy(), &args, Some(stdin), deadline) {
        Ok(done) => {
            out.write_all(&done.stdout).ok();
            done.status.unwrap_or(1)
        }
        Err(_) => 1,
    }
}

mod seen;
#[cfg(test)]
mod seen_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod usage_tests;

pub use seen::Seen;
