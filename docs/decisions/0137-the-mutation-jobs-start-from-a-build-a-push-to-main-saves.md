# 0137. The mutation jobs of a pull request start from a build a push to main saves

Date: 2026-12-12
Status: accepted; adds to 0130, 0134 and 0136

## Context
A shard that mutates the checkout (0136) still compiled the workspace from nothing for its first
mutant, 57 to 81 s in CI, and so did `mutants-baseline`. In one place a rebuild after a one-line
edit took 4.7 s against 44 s cold, measured locally. A push to main runs no mutation job (0089)
and builds coverage instrumented, so nothing on main built what these jobs could reuse.

## Decision
A push to main runs `warm-mutants`: `make warm-mutants` builds every package of the workspace one
at a time, as cargo-mutants builds a mutant of it and as an in-place run does (repository hidden,
`CARGO_INCREMENTAL=1`, no `CARGO_PROFILE_*`), and saves `target/`. `mutants` and
`mutants-baseline` of a pull request restore the newest, drop rust-cache, and save no build.
`scripts/warm-target.mjs` names the build and settles a restored one for these jobs and for
`test-macos` (0134): nothing restored, `target/` is removed; otherwise every tracked file is dated
now and what tests wrote in `target/` is removed. The name holds the runner OS, arch and image
(`ImageOS`, or `noimage` where the runner sets none), the kind of build, the toolchain file,
`Cargo.lock`, the build environment with any linker override, and the commit.

`warm-mutants` runs on the label the mutation jobs of a pull request run on, `ubuntu-26.04-arm`
(0130), and links as they do, through `scripts/ci-lld.sh`. A build saved on x64 is never restored
on arm64. The image is in the name because build scripts and test binaries linked against a newer
C library fail on an older one, and a mutant that does not build counts as unviable, which leaves
the score.

## Coverage is not restored
cargo-llvm-cov 0.9.2 runs `cargo clean` for every workspace member before it builds, unless given
`--no-clean` (`src/clean.rs`, `clean_partial`), and cargo 0.101.0 `clean` removes the member's
`incremental/<crate>-*` directories (`src/ops/cargo_clean.rs`). A restored build of the
workspace's crates would be deleted before it was used. Restoring only `incremental/` into an
empty target and passing `--no-clean` could work. It was not built: it changes the command whose
report is judged, raises the parts from 16 to 256 codegen units, and can save at most the
52 to 92 s a part compiles, against 59 to 391 s of tests; nobody has measured it.

## Alternatives
- Saving from `mutants-baseline` on main: it needs a change to prove, and runs the whole suite.
- A concurrency group that cancels an older `warm-mutants`: fewer saves, but it marks the older
  commit's run on main cancelled.
- rust-cache: it leaves out `incremental/` and the workspace's crates, and cleans `target/`.
- Copying `target/` for shards with two jobs: a copy at another path reuses nothing (0136).

## Consequences
- Shards of 16 mutants or more still copy the tree; their restore is wasted.
- The weekly run's mutation jobs are on x64 and restore nothing: no x64 build is saved.
- A new runner label for the mutation jobs has to be given to `warm-mutants` too; a test holds
  them equal.
- The arm64 save is what 0130 says `main` lacks, for the mutation jobs only: coverage parts still
  compile the dependencies from nothing.
- The image in the name is new to `test-macos` too, so its first build after this is cold.
- A miss, a failed restore or a new toolchain or `Cargo.lock` builds cold, as does the weekly run.
- Whatever stops a push to main from running `warm-mutants` or `test-macos` stops their saves.
- A pull request that edits the workflow can plant a `target-` entry in its own scope (0134), now
  also under the mutation jobs. Before merging one, check that
  `gh cache list --ref refs/pull/N/merge --key target-` is empty.
- Each push to main adds two entries, at 21 to 63 merges a day, to 10 GB of cache; 0.39 GB was
  in use before either. Entries seeded for a measurement were 0.38 GB on macOS and 0.31 GB on
  x64 Linux and 0.29 GB on arm64. The cache will fill within a day. Eviction is of the least
  recently read, and each run reads the newest. The sizes and restore times that a seed run logs
  decide whether this is kept: a restore that costs what it saves is a reason to take it out.
- On arm64, 100 mutants in 15 shards: a shard averaged 173 and 166 s with in-place shards and a
  cold build (2 runs), and 146, 142 and 141 s from the saved build (3 runs). The verdicts were
  identical (84 caught, 16 unviable, 0 missed). The canary failed on the restored build and the
  control passed.
- `crates/ccworld/build.rs` watches `crates/`, directories included, and a fresh checkout's are
  newer than any saved build, so by cargo's rule ccworld is recompiled however its files are
  dated; rustc's incremental cache is what is reused there. The dating of files decides for the
  other crates, so a canary of it has to break one of those.
- cargo-mutants already built each mutant incrementally on the one before. What is new is reuse
  across commits.
