//! Finds the git repository a working directory or a file is in, by reading the files git
//! leaves: `.git` as a folder, or as a file naming the git directory of a linked worktree.
//! It never runs `git`.
//!
//! Must not know: transcripts, the history, what the name is for.

use std::fs;
use std::path::{Path, PathBuf};

use crate::sys::read_capped;
use crate::text::clean;

/// The most of a `.git` file read: it holds one line, `gitdir: <path>`.
const GIT_FILE_CAP: u64 = 4096;

/// The name of the repository that holds `dir`: the folder that holds `.git` (searched for in
/// `dir` and each folder above it), and for a linked worktree the folder that holds the main
/// repository's `.git`. `None` when `dir` is gone, there is no repository, or a `.git` file
/// points nowhere.
pub fn name_of(dir: &Path) -> Option<String> {
    if !dir.is_dir() {
        return None;
    }
    let holder = holder_of(dir)?;
    let root = main_of(holder, holder)?;
    let name = clean(root.file_name()?.to_str()?);
    (!name.is_empty()).then_some(name)
}

/// Where a file lies in its repository.
#[derive(Debug, PartialEq, Eq)]
pub struct Place {
    /// The folder holding the main repository's `.git`, links resolved.
    pub main: PathBuf,
    /// The working copy that holds the file, links resolved: `main`, or a linked worktree.
    pub copy: PathBuf,
    /// The file's path inside `copy`.
    pub inside: PathBuf,
}

/// The repository that holds the absolute path `file`, which need not exist. `None` without
/// one, or when a `.git` file points nowhere. Reads at most that one `.git` file.
pub fn place_of(file: &Path) -> Option<Place> {
    let holder = holder_of(file.parent()?)?;
    let copy = fs::canonicalize(holder).ok()?;
    Some(Place {
        main: main_of(holder, &copy)?,
        copy,
        inside: file.strip_prefix(holder).ok()?.to_path_buf(),
    })
}

/// `dir` or the nearest folder above it that holds `.git`.
fn holder_of(dir: &Path) -> Option<&Path> {
    dir.ancestors().find(|a| a.join(".git").exists())
}

/// The folder holding the main repository's `.git`, for the working copy `holder`: `own`,
/// which is `holder` however its caller spells it, unless `.git` is a file naming the git
/// directory of a linked worktree. `None` when that file cannot be read or points nowhere.
fn main_of(holder: &Path, own: &Path) -> Option<PathBuf> {
    let git = holder.join(".git");
    if git.is_dir() {
        return Some(own.to_path_buf());
    }
    let text = read_capped(&git, GIT_FILE_CAP).ok()??;
    let target = text.lines().next()?.strip_prefix("gitdir:")?.trim();
    let gitdir = fs::canonicalize(holder.join(target)).ok()?;
    Some(main_folder(&gitdir).unwrap_or_else(|| own.to_path_buf()))
}

/// The folder holding the main repository's `.git`, when `gitdir` is `<main>/.git/worktrees/<n>`.
fn main_folder(gitdir: &Path) -> Option<PathBuf> {
    let worktrees = gitdir.parent()?;
    if worktrees.file_name()? != "worktrees" {
        return None;
    }
    let common = worktrees.parent()?;
    let holder = if common.file_name()? == ".git" {
        common.parent()?
    } else {
        common
    };
    Some(holder.to_path_buf())
}

#[cfg(test)]
mod tests;
