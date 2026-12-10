//! Finds the name of the git repository a working directory is in, by reading the files git
//! leaves: `.git` as a folder, or as a file naming the git directory of a linked worktree.
//! It never runs `git` and never hands out a path, only the name of one folder.
//!
//! Must not know: transcripts, the history, what the name is for.

use std::fs;
use std::path::Path;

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
    let holder = dir.ancestors().find(|a| a.join(".git").exists())?;
    let git = holder.join(".git");
    let root = if git.is_dir() {
        holder.to_path_buf()
    } else {
        let text = read_capped(&git, GIT_FILE_CAP).ok()??;
        let target = text.lines().next()?.strip_prefix("gitdir:")?.trim();
        let gitdir = fs::canonicalize(holder.join(target)).ok()?;
        main_folder(&gitdir).unwrap_or_else(|| holder.to_path_buf())
    };
    let name = clean(root.file_name()?.to_str()?);
    (!name.is_empty()).then_some(name)
}

/// The folder holding the main repository's `.git`, when `gitdir` is `<main>/.git/worktrees/<n>`.
fn main_folder(gitdir: &Path) -> Option<std::path::PathBuf> {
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
