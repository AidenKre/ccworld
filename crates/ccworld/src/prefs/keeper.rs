//! The `keeper` object of the settings file: its fields read over a base launch profile, and
//! written back one changed field at a time (docs/decisions/0031). `session_file` and `command`
//! are read but never written: only the owner's own hand sets them (docs/decisions/0060, 0061).
//!
//! Must not know: where the built-in profile lives, how the keeper is started, or which extra
//! arguments a safe keeper takes.

use std::io::{self, ErrorKind};
use std::path::Path;

use ccworld_json::Value;

use crate::claude::settings_gen::Profile;

/// The key of the object in the settings file.
const KEY: &str = "keeper";

/// `base` with every usable field of the settings object `root` laid over it.
///
/// `dir` and `session_file` must be absolute paths, `model` and `name` non-empty strings,
/// `args` a list holding only strings, `command` such a list of which the first, the program,
/// is not empty, and `safety` a boolean; anything else leaves the field
/// of `base`. A usable `dir` that is not the directory of `base` also drops the notes file,
/// which belongs there.
pub(super) fn read(root: Option<&Value>, base: &Profile) -> Profile {
    let mut profile = base.clone();
    let Some(keeper) = root.and_then(|root| root.get(KEY)) else {
        return profile;
    };
    let text = |key| {
        keeper
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    };
    let elsewhere = |dir: &&Path| dir.is_absolute() && *dir != base.directory;
    if let Some(dir) = text("dir").map(Path::new).filter(elsewhere) {
        profile.directory = dir.to_path_buf();
        profile.notes = None;
    }
    if let Some(model) = text("model") {
        profile.model = model.to_string();
    }
    if let Some(name) = text("name") {
        profile.name = name.to_string();
    }
    // One bad element spoils the list: dropping only that one could turn a flag's value into
    // an argument of its own.
    let args = keeper.get("args").and_then(Value::as_array);
    if let Some(args) = args.and_then(|all| {
        all.iter()
            .map(|arg| arg.as_str().map(str::to_string))
            .collect()
    }) {
        profile.extra_args = args;
    }
    if let Some(file) = text("session_file")
        .map(Path::new)
        .filter(|f| f.is_absolute())
    {
        profile.session_file = Some(file.to_path_buf());
    }
    // One bad element spoils the command too: dropping one could make an option the program.
    let command: Option<Vec<String>> =
        keeper
            .get("command")
            .and_then(Value::as_array)
            .and_then(|all| {
                all.iter()
                    .map(|arg| {
                        arg.as_str()
                            .filter(|a| !a.contains('\0'))
                            .map(str::to_string)
                    })
                    .collect()
            });
    if let Some(command) = command.filter(|c| c.first().is_some_and(|program| !program.is_empty()))
    {
        profile.command = Some(command);
    }
    if let Some(safety) = keeper.get("safety").and_then(Value::as_bool) {
        profile.safety = safety;
    }
    profile
}

/// Writes into the settings object `root` the fields of `after` that differ from `before`. An
/// empty directory removes `dir`; the notes file is not stored. Every other member stays where
/// it is, and with no difference `root` is not touched.
///
/// `Err` when the new directory is not UTF-8, so JSON cannot name it.
pub(super) fn write(root: &mut Value, before: &Profile, after: &Profile) -> io::Result<()> {
    let mut changed: Vec<(&str, Option<Value>)> = Vec::new();
    if after.directory != before.directory {
        let dir = after.directory.to_str().ok_or_else(|| {
            io::Error::new(
                ErrorKind::InvalidInput,
                "the keeper's directory is not UTF-8",
            )
        })?;
        changed.push(("dir", (!dir.is_empty()).then(|| dir.into())));
    }
    if after.model != before.model {
        changed.push(("model", Some(after.model.as_str().into())));
    }
    if after.name != before.name {
        changed.push(("name", Some(after.name.as_str().into())));
    }
    if after.extra_args != before.extra_args {
        let args = after.extra_args.iter().map(|arg| arg.as_str().into());
        changed.push(("args", Some(Value::Array(args.collect()))));
    }
    if after.safety != before.safety {
        changed.push(("safety", Some(after.safety.into())));
    }
    if changed.is_empty() {
        return Ok(());
    }
    if root.get(KEY).and_then(Value::as_object).is_none() {
        root.set(KEY, Value::Object(Vec::new()));
    }
    if let Some(keeper) = root.get_mut(KEY) {
        for (key, value) in changed {
            match value {
                Some(value) => {
                    keeper.set(key, value);
                }
                None => {
                    keeper.remove(key);
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
