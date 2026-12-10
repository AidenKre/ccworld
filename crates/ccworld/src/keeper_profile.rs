//! The built-in keeper profile: the directory it is started in and the files shipped inside the
//! binary that are written there once (docs/decisions/0034).
//!
//! Must not know: how the keeper is started, the terminal, or ccworld's settings file.

use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use crate::claude::settings_gen::Profile;
use crate::paths::Paths;
use crate::sys::{create_once, ensure_private_dir};

/// The notes file, the one file a safe built-in keeper may edit.
const NOTES: &str = "notes.md";

/// The instructions shipped for the keeper, which hold its defence against instructions found
/// in other sessions' text.
pub const SHIPPED_INSTRUCTIONS: &str = include_str!("keeper_profile/instructions.md");

/// What is written, by path inside the keeper's directory. The sources have other names, so
/// that Claude Code working on this repository does not take them for its own instructions.
const FILES: [(&str, &str); 5] = [
    ("CLAUDE.md", SHIPPED_INSTRUCTIONS),
    (NOTES, include_str!("keeper_profile/notes.md")),
    (
        ".claude/skills/brief/SKILL.md",
        include_str!("keeper_profile/brief.md"),
    ),
    (
        ".claude/skills/relay/SKILL.md",
        include_str!("keeper_profile/relay.md"),
    ),
    (
        ".claude/skills/usage/SKILL.md",
        include_str!("keeper_profile/usage.md"),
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
/// A link where a directory below the keeper's belongs is an `Err`: the files there would be
/// wherever it points, among the user's own skills for one.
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
        make_parents(&directory, Path::new(name))?;
        let file = directory.join(name);
        // Looked for first, so that a start with every file in place writes and syncs nothing.
        if fs::symlink_metadata(&file).is_ok() {
            continue;
        }
        if create_once(&file, text.as_bytes(), 0o600)? {
            written.push(file);
        }
    }
    Ok(written)
}

/// Makes each directory of `file`'s path below `root`, one at a time so that each is seen to
/// be a directory and not a link before anything is made or looked for under it.
fn make_parents(root: &Path, file: &Path) -> io::Result<()> {
    let mut directory = root.to_path_buf();
    for part in file.parent().into_iter().flat_map(Path::components) {
        directory.push(part);
        match fs::DirBuilder::new().mode(0o700).create(&directory) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
        if !fs::symlink_metadata(&directory)?.is_dir() {
            let shown = directory.display();
            let message = format!("{shown} is a link or a file, not a directory");
            return Err(io::Error::new(ErrorKind::InvalidInput, message));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
