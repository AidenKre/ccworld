//! The built-in keeper profile: the directory it is started in and the files shipped inside the
//! binary that are written there once (docs/decisions/0034).
//!
//! Must not know: how the keeper is started, the terminal, or ccworld's settings file.

use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;

use crate::claude::settings_gen::Profile;
use crate::paths::Paths;
use crate::sys::{create_once, ensure_private_dir};

/// The notes file, the one file a safe built-in keeper may edit.
const NOTES: &str = "notes.md";

/// What is written, by path inside the keeper's directory. The sources have other names, so
/// that Claude Code working on this repository does not take them for its own instructions.
const FILES: [(&str, &str); 4] = [
    ("CLAUDE.md", include_str!("keeper_profile/instructions.md")),
    (NOTES, include_str!("keeper_profile/notes.md")),
    (
        ".claude/skills/brief/SKILL.md",
        include_str!("keeper_profile/brief.md"),
    ),
    (
        ".claude/skills/relay/SKILL.md",
        include_str!("keeper_profile/relay.md"),
    ),
];

/// The profile used for each field the settings file does not give: the directory `keeper` in
/// ccworld's configuration directory, with its notes file.
pub fn builtin_profile(paths: &Paths) -> Profile {
    let directory = paths.config_dir.join("keeper");
    let notes = Some(directory.join(NOTES));
    Profile {
        notes,
        ..Profile::new(directory)
    }
}

/// If `profile` is started in the built-in directory, makes that directory, private to `uid`,
/// and writes each shipped file that has nothing at its path. Whatever is there already, an
/// edited file or a link, is left as it is. A directory of the user's own is not touched.
///
/// Returns the files written. `Err` when the directory cannot be used or a file cannot be
/// written; the files written before that stay.
pub fn install(profile: &Profile, paths: &Paths, uid: u32) -> io::Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    let directory = builtin_profile(paths).directory;
    if profile.directory != directory {
        return Ok(written);
    }
    ensure_private_dir(&directory, uid)?;
    for (name, text) in FILES {
        let file = directory.join(name);
        // Looked for first, so that a start with every file in place writes and syncs nothing.
        if fs::symlink_metadata(&file).is_ok() {
            continue;
        }
        if let Some(parent) = file.parent() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)?;
        }
        if create_once(&file, text.as_bytes(), 0o600)? {
            written.push(file);
        }
    }
    Ok(written)
}

#[cfg(test)]
mod tests;
