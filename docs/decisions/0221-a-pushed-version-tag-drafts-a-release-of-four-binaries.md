# 0221. A pushed version tag drafts a release of four binaries

Date: 2026-12-24
Status: accepted

## Context

The only way to install ccworld is to build it with the pinned toolchain. Ready-made binaries
need a place and a way to be made, and a release is public and hard to take back.

## Decision

`.github/workflows/release.yml` runs on a pushed tag `vX.Y.Z` and on nothing else, and makes a
draft release that a person publishes by hand. The tag must equal the version in `Cargo.toml`.

- Targets: `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-musl` and
  `aarch64-unknown-linux-musl`, each built and run on its own architecture.
- Linux is static musl: the dependency tree has no C to compile, so it costs one
  `rustup target add`, and one file then runs on any distribution, whatever its glibc.
- Builds use the pinned toolchain, `--locked` and the `release` profile.
- Each archive holds the binary, `LICENSE`, `README.md` and the licences of the crates linked
  into it, and has a `.sha256` file beside it.
- Only the job that drafts the release may write, and it checks nothing out.

## Alternatives

- gnu Linux built on the oldest runner: still tied to that runner's glibc or newer.
- Profile-guided builds, as `make install` does: a bench run of a minute on each runner, for a
  gain recorded as slight (record 0170). Can be added later.
- A release tool such as cargo-dist: a generated workflow to keep up with, for four builds.
- Publishing at once: one mistaken tag would be public.

## Consequences

The musl builds are not what CI tests (glibc), and the macOS binaries are not signed with a
Developer ID or notarised, so a browser download is stopped by Gatekeeper until the person
allows it. Revisit both when releases are in use.
