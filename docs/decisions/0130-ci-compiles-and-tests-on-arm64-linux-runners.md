# 0130. CI compiles and tests on arm64 Linux runners

Date: 2026-12-12
Status: accepted

## Context
The coverage parts and the mutation shards are most of the CI time, and the x64 runners GitHub
hands out differ widely in speed (0103). CI run 49038026493 (first attempt) ran both
architectures on one commit. arm64 was 1.08 to 1.92 times as fast in the coverage parts and 1.15
to 2.22 times in the mutation shards. The results were the same: 36,829 lines measured on each with
none differing, and on each the same 100 mutants with 84 caught, 0 missed, 0 timed out and 16
unviable.

## Decision
The jobs that compile and test on Linux (`mutants`, `mutants-baseline`, `full-checks`) run on
`ubuntu-24.04-arm`. The jobs that build nothing stay on x64: listing mutants and adding up results
do not depend on the processor, and nothing in `crates/` is compiled for one architecture only.
`test-macos` is as before.

- aarch64 links with GNU ld by default, so `scripts/ci-lld.sh` points cargo at the toolchain's
  rust-lld, which x86_64 already uses.
- cargo-mutants 27.1.0 has no aarch64 Linux binary, and taiki-e/install-action would fall back to a
  third party's. It is built from crates.io and kept with `actions/cache`, keyed on version and
  architecture.
- gitleaks is the official `linux_arm64` archive; its pinned SHA-256 is the one in the release's
  `gitleaks_8.30.1_checksums.txt`.

## Rules this sets
- The memory cap is set through `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER`. Cargo ignores the
  variable of another triple without a word, so a change of `runs-on` changes the variable with
  it. A test of the gate pins both.
- `mutants-baseline` runs on the same runner type as the shards (0129).
- A new cargo-mutants version changes the version in the cache key and in the install command of
  both jobs, and in `mutants-plan`.

## Alternatives
- All jobs on arm64: the others build nothing, and `mutants-plan` would have to build cargo-mutants.
- gitleaks and the static checks in an x64 job of their own: one more job and one more toolchain
  and build, to keep a download URL.

## Consequences
CI no longer compiles the x86_64 Linux build, so a fault that only shows there is not found.
A job that finds no cached cargo-mutants builds it first, 30 to 50 s. Pull requests can read only
their own caches and `main`'s, and these jobs do not run on a push, so `main`'s copy comes from the
weekly run; until then the first run of each pull request builds it.
