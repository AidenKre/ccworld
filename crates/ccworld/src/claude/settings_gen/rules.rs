//! The approval Claude Code saves when "don't ask again" is chosen on a keeper's send: where
//! that file is, whether it holds the approval, and how it is taken out.
//!
//! Must not know: which processes are running, or how the keeper is started.

use super::SEND_TOOL;
use crate::claude::settings::MAX_SETTINGS;
use crate::claude::settings_write::write_settings;
use crate::sys::{read_capped, read_capped_bytes};
use ccworld_json::Value;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The most bytes read of a `.git` or `commondir` file, which hold one path.
const MAX_POINTER: u64 = 64 << 10;

/// What was done with a rule file this run had not yet cleared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cleanup {
    /// There is no file.
    Absent,
    /// The file holds no `SendMessage` allow rule.
    Unchanged,
    /// The rule was taken out.
    Removed,
    /// This run had cleared the file before, so it was not looked at.
    Kept,
}

/// The file Claude Code saves a keeper's approval in, for a session started in `directory`:
/// `.claude/settings.local.json` at the root of the main git repository holding it, also from
/// a linked worktree, or in `directory` itself outside a repository (docs/decisions/0025).
///
/// Reads the `.git` files; runs nothing. Whatever honours a saved approval must look here too.
pub fn rule_file(directory: &Path) -> PathBuf {
    // Claude Code sees its working directory with links resolved.
    let directory = fs::canonicalize(directory).unwrap_or_else(|_| directory.to_path_buf());
    let root = directory.ancestors().find_map(repository_root);
    root.unwrap_or(directory)
        .join(".claude/settings.local.json")
}

/// The main repository's root, if `at` holds `.git`.
fn repository_root(at: &Path) -> Option<PathBuf> {
    let dot_git = at.join(".git");
    if dot_git.is_dir() {
        Some(at.to_path_buf())
    } else if dot_git.is_file() {
        // A `.git` file that is not a linked worktree's (a submodule's) marks its own root.
        Some(main_root(at, &dot_git).unwrap_or_else(|| at.to_path_buf()))
    } else {
        None
    }
}

/// Follows a linked worktree's `.git` file at `at` to the main repository, as Claude Code
/// does: only when its `gitdir:` is directly in the common directory's `worktrees` and that
/// directory's `gitdir` file points back at `at`. The common directory of a bare repository is
/// the repository itself.
fn main_root(at: &Path, dot_git: &Path) -> Option<PathBuf> {
    let line = pointer(dot_git)?;
    let git_dir = fs::canonicalize(at.join(line.strip_prefix("gitdir:")?.trim_start())).ok()?;
    let common = fs::canonicalize(git_dir.join(pointer(&git_dir.join("commondir"))?)).ok()?;
    let back = fs::canonicalize(git_dir.join(pointer(&git_dir.join("gitdir"))?)).ok()?;
    if git_dir.parent()? != common.join("worktrees") || back != dot_git {
        return None;
    }
    if common.file_name()? == ".git" {
        common.parent().map(Path::to_path_buf)
    } else {
        Some(common)
    }
}

/// The text of a one-line git file, without its line ending.
fn pointer(path: &Path) -> Option<String> {
    let text = read_capped(path, MAX_POINTER).ok()??;
    Some(text.trim_end_matches(['\r', '\n']).to_string())
}

/// Takes every allow entry equal to `SendMessage` out of the rule file at `path`, however old.
///
/// The file is rewritten only when an entry is removed, then pretty-printed with every other
/// rule and key kept (docs/decisions/0007). Never returns [`Cleanup::Kept`].
///
/// `Err`, writing nothing, when the file cannot be read, is not a JSON object, has a key twice
/// in one object, or cannot be replaced.
pub fn expire(path: &Path) -> io::Result<Cleanup> {
    let Some((bytes, mut value)) = read_rules(path)? else {
        return Ok(Cleanup::Absent);
    };
    if !remove_rule(&mut value) {
        return Ok(Cleanup::Unchanged);
    }
    let mut text = value.to_pretty();
    text.push('\n');
    write_settings(path, Some(&bytes), text.as_bytes())?;
    Ok(Cleanup::Removed)
}

/// When the rule file at `path` was last modified, in milliseconds since the epoch, if it
/// holds the allow rule. `None` also when anything about it cannot be read.
pub(super) fn allowed_since(path: &Path) -> Option<u64> {
    let modified = fs::metadata(path).and_then(|meta| meta.modified()).ok()?;
    let (_, mut value) = read_rules(path).ok()??;
    remove_rule(&mut value).then(|| millis(modified))
}

/// The bytes and value of the rule file at `path`; `None` if there is none.
fn read_rules(path: &Path) -> io::Result<Option<(Vec<u8>, Value)>> {
    let Some(bytes) = read_capped_bytes(path, MAX_SETTINGS)? else {
        if fs::symlink_metadata(path).is_ok() {
            return Err(invalid("it is too large or not a regular file"));
        }
        return Ok(None);
    };
    let value = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|text| ccworld_json::parse(text).ok())
        .filter(|value| value.as_object().is_some())
        .ok_or_else(|| invalid("it is not a JSON object"))?;
    if value.duplicate_keys() {
        return Err(invalid("it has the same key twice in one object"));
    }
    Ok(Some((bytes, value)))
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, reason)
}

/// Removes `SendMessage` from `permissions.allow`; true if it was there.
fn remove_rule(settings: &mut Value) -> bool {
    let allow = settings
        .get_mut("permissions")
        .and_then(|permissions| permissions.get_mut("allow"));
    let Some(Value::Array(rules)) = allow else {
        return false;
    };
    let before = rules.len();
    rules.retain(|rule| rule.as_str() != Some(SEND_TOOL));
    rules.len() != before
}

/// `time` in whole milliseconds since the epoch.
fn millis(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests;
