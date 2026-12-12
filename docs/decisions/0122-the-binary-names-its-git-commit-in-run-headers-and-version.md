# 0122. The binary names its git commit in run headers and in --version

Date: 2026-12-12
Status: accepted

## Context
A profile run file records the numbers of one session but not the program that produced
them, and `ccworld --version` printed the crate version, `0.0.0`, which never changes. A run
could not be tied to the binary that made it, so two runs taken before and after a change
could not be compared with confidence.

## Decision
`build.rs` sets `CCWORLD_BUILD` from `git rev-parse --short HEAD`, with `-dirty` appended when
`git status --porcelain` reports anything, and `unknown` when git is missing or the source is
not a checkout. Two consequences are fixed in the format:

- The first line of every run file gains a `"build"` member after `"ccworld"`, holding that
  value as a string.
- `ccworld --version` prints `ccworld <version> (<build>)` on one line.

A run whose header has no `build` member is read as `unknown`. `profile report` lists each
run's file name and build, in text and as the `run_builds` array in JSON.

## Alternatives
- `git describe` or a tag-based version: this repository has no release tags, so it would
  print a bare hash or fail.
- A build timestamp: differs on every build of the same commit and says nothing about the code.
- Reading git at run time: a binary copied elsewhere would name a checkout it was not built
  from, and a run would need the repository present to be read.
- The `vergen` or `built` crates: they do the same job but are a new dependency, which
  CONSTRAINTS.md reserves for the owner. The standard library is enough.

## Consequences
Runs can be compared by build, and an old run is still readable: its build shows as `unknown`,
never as an error. The field name and the `unknown` value are now part of the run file format;
a later writer must keep them or write a new record. The dirty mark is as of the build script's
last run. The script reruns when this checkout's HEAD, the index, the ref store (`refs` and
`packed-refs`), or anything under `crates/` or the workspace `Cargo.toml` changes. An edit
anywhere else in the repository (docs, scripts, CI files) reruns nothing, so the mark stays
stale until a watched path changes: a binary built from a tree whose only edits are there reads
as clean. A tarball or a copy without `.git` always reads `unknown`, which is the reason to
revisit this if release binaries need a commit name.
