//! Estimates the context size at which Claude Code auto-compacts a session.
//!
//! Inputs are Claude Code's settings files and model catalog, calibrated by the session's own
//! last auto-compaction. Paths, reading and parsing are separate calls so a caller can cache
//! parsed files by (path, mtime, len).
//!
//! Must not know: context token counts, caching, scheduling, state rules, pixels.

use crate::sys;
use ccworld_json::{Value, parse};
use std::fs;
use std::path::{Path, PathBuf};

/// Tokens Claude Code keeps free below the window when it decides to compact.
pub const RESERVE: u64 = 33_000;
/// Largest settings or catalog file read; a planted huge file is ignored.
pub const MAX_FILE: u64 = 1024 * 1024;

/// Window of a 1M-token model, and the auto-compaction window Claude Code picks on it.
const MILLION: u64 = 1_000_000;
const AUTO_ON_MILLION: u64 = 400_000;
/// Ceiling for any window read from a file, so the percentage multiply cannot overflow.
const MAX_WINDOW: u64 = 10_000_000;
/// Marks a model id as the 1M-token variant.
const ONE_M: &str = "[1m]";
/// Window assumed when the catalog does not know the model.
const UNKNOWN_WINDOW: u64 = 200_000;

/// What the estimate is computed from.
pub struct PointInputs<'a> {
    /// Model id as the session reports it, possibly with a `[1m]` suffix.
    pub model: Option<&'a str>,
    /// Parsed settings objects, lowest precedence first.
    pub settings: &'a [Value],
    /// The model's window from the catalog, if known.
    pub catalog_window: Option<u64>,
    /// `preTokens` of the session's last auto-compaction, if it had one.
    pub calibrated: Option<u64>,
}

/// The settings files that matter for a session in `cwd`: user, project, local; lowest
/// precedence first.
pub fn settings_paths(claude_dir: &Path, cwd: &Path) -> [PathBuf; 3] {
    [
        claude_dir.join("settings.json"),
        cwd.join(".claude").join("settings.json"),
        cwd.join(".claude").join("settings.local.json"),
    ]
}

/// The JSON object in `text`; `None` for damaged text or any other kind of value.
pub fn parse_settings(text: &str) -> Option<Value> {
    parse(text).ok().filter(|v| v.as_object().is_some())
}

/// Reads and parses a settings file; `None` when it is missing, not a regular file, over
/// [`MAX_FILE`] bytes or not a JSON object.
pub fn read_settings(path: &Path) -> Option<Value> {
    parse_settings(&sys::read_capped(path, MAX_FILE).ok()??)
}

/// The window of `model` in the catalog files of `catalog_dir`: the exact id, else the longest
/// catalog id the model starts with. Damaged files are skipped. A trailing `[1m]` means a
/// 1,000,000-token window whatever the catalog says for the base id.
pub fn catalog_window(catalog_dir: &Path, model: &str) -> Option<u64> {
    if model.ends_with(ONE_M) {
        return Some(MILLION);
    }
    let mut files: Vec<PathBuf> = fs::read_dir(catalog_dir)
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let mut best: Option<(usize, u64)> = None;
    for file in files {
        let Some(catalog) = read_settings(&file) else {
            continue;
        };
        let models = catalog.get_path(&["catalog", "config", "models"]);
        for entry in models.and_then(Value::as_array).unwrap_or(&[]) {
            let Some(id) = entry.get("id").and_then(Value::as_str) else {
                continue;
            };
            let window = entry.get_path(&["runtime", "max_input_tokens"]);
            let Some(window) = window.and_then(Value::as_u64) else {
                continue;
            };
            let window = window.min(MAX_WINDOW);
            if id == model {
                return Some(window);
            }
            if model.starts_with(id) && best.is_none_or(|(len, _)| id.len() > len) {
                best = Some((id.len(), window));
            }
        }
    }
    best.map(|(_, w)| w)
}

/// A number, or a string holding one.
fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.trim().parse().ok())
}

/// The first value `find` yields over `settings`, highest precedence first.
fn first<'a>(
    settings: &'a [Value],
    find: impl Fn(&'a Value) -> Option<&'a Value>,
) -> Option<&'a Value> {
    settings.iter().rev().find_map(find)
}

/// The configured window: `None` for nothing set or `"auto"`.
fn configured_window(i: &PointInputs) -> Option<u64> {
    let env = first(i.settings, |s| {
        s.get_path(&["env", "CLAUDE_CODE_AUTO_COMPACT_WINDOW"])
    });
    let per_model = i.model.and_then(|m| {
        let bare = m.strip_suffix(ONE_M).unwrap_or(m);
        first(i.settings, |s| {
            let table = s.get("modelSettings")?;
            let entry = table.get(m).or_else(|| table.get(bare))?;
            entry.get("autoCompactWindow")
        })
    });
    let global = first(i.settings, |s| s.get("autoCompactWindow"));
    env.or(per_model)
        .or(global)
        .and_then(number)
        .filter(|&w| w > 0)
}

/// The estimated context size at which the session auto-compacts, or `None` when auto
/// compaction is off. A calibration wins over every setting.
pub fn compaction_point(i: &PointInputs) -> Option<u64> {
    if let Some(c) = i.calibrated.filter(|&c| c > 0) {
        return Some(c);
    }
    let enabled = first(i.settings, |s| {
        s.get("autoCompactEnabled")
            .filter(|v| v.as_bool().is_some())
    })
    .and_then(Value::as_bool)
    .unwrap_or(true);
    if !enabled {
        return None;
    }
    let model_window = i.catalog_window.unwrap_or(UNKNOWN_WINDOW).min(MAX_WINDOW);
    let big = model_window >= MILLION;
    let configured = configured_window(i);
    let window = match configured {
        Some(w) => w.min(model_window),
        None if big => AUTO_ON_MILLION,
        None => model_window,
    };
    let pct = first(i.settings, |s| {
        s.get_path(&["env", "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"])
    })
    .and_then(number)
    .filter(|p| (1..=100).contains(p));
    Some(match pct {
        Some(p) => {
            let base = if configured.is_none() && big {
                MILLION
            } else {
                window
            };
            (base * p / 100).max(1)
        }
        None => window.saturating_sub(RESERVE).max(1),
    })
}

#[cfg(test)]
mod tests;
