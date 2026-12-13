# 0130. Pull requests compile and test on arm64, and main on x64

Date: 2026-12-12
Status: accepted

## Context
The coverage parts and the mutation shards are most of the CI time, and the x64 runners GitHub
hands out differ widely in speed (0103). CI run 49038026493 (first attempt) ran both
architectures on one commit. arm64 was 1.08 to 1.92 times as fast in the coverage parts and 1.15
to 2.22 times in the mutation shards. The results were the same: 36,829 lines measured on each with
none differing, and on each the same 100 mutants with 84 caught, 0 missed, 0 timed out and 16
unviable. Its arm64 runners were `ubuntu-24.04-arm`. The label chosen below is the image of the Ubuntu
release that `ubuntu-latest` runs.

## Decision
The jobs that compile and test on Linux (`mutants`, `mutants-baseline`, `full-checks`) run on
`ubuntu-26.04-arm` for a pull request and on `ubuntu-latest` (x64) for a push to `main` and the
weekly run. A pull request waits less, and x86_64 is still compiled and tested on every merge.
The jobs that build nothing stay on x64: listing mutants and adding up results do not depend on
the processor, and nothing in `crates/` is compiled for one architecture only. `test-macos` is as
before.

- aarch64 links with GNU ld by default, so there `scripts/ci-lld.sh` points cargo at the
  toolchain's rust-lld, which x86_64 already uses.
- cargo-mutants 27.1.0 has no aarch64 Linux binary, and taiki-e/install-action would fall back to a
  third party's. On arm64 it is built from crates.io and kept with `actions/cache`, keyed on
  version and architecture. x64 installs the published binary.
- The cached binary has no checksum: upstream publishes none, and nothing promises that another
  build from source gives the same bytes. So `mutants` and `mutants-baseline` save it right after
  building it, before any test of the change runs, and not at the end of the job.
- A pull request can read only its own caches and `main`'s. So on a push and on the weekly run
  `cargo-mutants-cache`, an arm64 job, restores that cache and builds cargo-mutants only when it is
  missing.
- gitleaks is the official archive of the runner's architecture, each with the pinned SHA-256 that
  the release's `gitleaks_8.30.1_checksums.txt` gives it.

## Rules this sets
- The memory cap is set through both `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER` and
  `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER`. Cargo ignores the variable of another triple
  without a word, so a job with only one of them runs uncapped on the other architecture. A test
  of the gate pins both.
- `mutants-baseline` runs on the same runner type as the shards (0129).
- A new cargo-mutants version changes the version in the cache key and the install command of
  `mutants`, `mutants-baseline` and `cargo-mutants-cache`, which a test holds equal, in both
  install-action lists, and in `mutants-plan`.

## Alternatives
- arm64 for every event: x86_64 Linux would be compiled and tested nowhere.
- Both architectures on every pull request: twice the runners out of the 20 the account runs at once.
- cargo-mutants from source on x64 too: one path, but a build where a published binary works.

## Consequences
A fault that only shows on x86_64 is found after the merge, by the run on `main`.
`main` saves no arm64 build of the dependencies, so the first run of each pull request compiles
them from nothing (a coverage part's whole cold compile took 81 s).
