# 0184. An edit is told by hashes of its path

Date: 2026-12-23
Status: accepted

## Context

Two sessions that edit one file overwrite each other, and only a program that watches both can
say so (issue 485). The event line keeps the file name alone, which two files may share. The
whole path names a person's folders, and event files are kept for days.

## Decision

For a `PostToolUse` of `Edit`, `Write`, `MultiEdit` or `NotebookEdit` the line gains two
optional keys, each 16 hex digits of FNV-1a (`paths::fnv1a`):

- `file`: the whole path. In a repository the links above the working copy are resolved.
- `place`: the folder of the main repository, a NUL, and the path inside the working copy. It
  is the same in every worktree, and left out without a repository.

They are new optional keys, so the format stays v1 (record 0006). A value that is not 16 hex
digits reads as absent.

## Alternatives

- **The path itself.** The plainest, but it puts folder names on disk.
- **A cryptographic hash.** A dependency. FNV-1a of a path can be guessed back by trying paths,
  so it keeps paths out of sight and nothing more; the files are private to the user (0006).
- **A JSON number.** A reader that goes through a double would lose digits.
- **The app working out the place.** It never sees the path, and a worktree may be gone by the
  time it reads the line.

## Consequences

Every edit costs the hook a search for `.git` above the file and at most one small file read.
The hashes are part of the file format: changing how either is made makes lines written before
and after disagree for 30 minutes. A path reached by two names outside a repository counts as
two files.
