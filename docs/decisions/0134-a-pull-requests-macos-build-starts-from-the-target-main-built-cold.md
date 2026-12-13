# 0134. A pull request's macOS build starts from the target directory a push to main built

Date: 2026-12-12
Status: accepted

## Context
The macOS job is often the last to end, and 108 to 173 s of it compiled the workspace's own
crates from nothing. rust-cache sets `CARGO_INCREMENTAL=0` and keeps neither the workspace
crates nor `incremental/`. A checkout gives every source a new mtime, so cargo runs rustc again
whatever was cached; rustc's incremental cache is keyed on content and is what can be reused.

## Decision
`test-macos` drops rust-cache and runs with `CARGO_INCREMENTAL=1` at the default 256 codegen
units. A local reading on a Mac with 3 build jobs: cold build 45.7 s; warm rebuild of one pull
request's diff 22.3 s at 256 units and 30.7 s at 16; test time within noise; `target/` 1.1 GB
either way. A push to main builds from nothing and, when its tests pass, saves the whole `target/` with
`actions/cache/save`, named by runner OS and arch, toolchain file, `Cargo.lock`, build
environment and commit. A pull request restores the newest with the same name up to the commit,
and saves nothing.

## Alternatives
- Restoring on main too: each save would carry the last one's leftovers, so the cache would
  grow without end and main would never be tested as a clean build. No one waits for that run.
- Setting source mtimes back to what the cached build saw: cargo would keep outputs of changed
  sources and test the old code. Sources are only ever dated later, never earlier.
- rust-cache with `cache-workspace-crates`: it still leaves out `incremental/`, and it cleans
  the target directory in its own steps.

## Consequences
- A cancelled or failed push to main saves nothing; pull requests use the one before it. That is
  less reuse, not a wrong result. Whatever stops a push to main from running this job (skipping
  an already tested merge) stops the cache from being renewed, and must keep this job.
- A miss, a failed restore or a change of toolchain or `Cargo.lock` builds cold.
- What a pull request's run saves is scoped to that pull request, so it cannot reach main even
  if the pull request edits the workflow.
- Such an edit can plant a `target-` entry in the pull request's own scope and then be reverted,
  leaving later runs of that pull request to build on it (rust-cache already allowed this for
  dependencies). Before merging a pull request that touched the workflow, check that
  `gh cache list --ref refs/pull/N/merge --key target-` is empty.
- Each push to main adds one entry to the repository's 10 GB of cache, shared with rust-cache's.
  Older entries are no longer read and so are the first to be evicted. An entry too large or too
  slow to restore would be a reason to revisit this.
- The tests run code cut into 256 units, where the builds before had 16.
