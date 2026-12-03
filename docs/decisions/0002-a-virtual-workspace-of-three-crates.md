# 0002. ccworld is a virtual workspace of three crates, with the lints in one place

Date: 2026-12-03
Status: accepted

## Context

The terminal adapter must be a boundary the compiler enforces (CONSTRAINTS.md, "Decided, not
yet enforced"), and the JSON reader is written in-house. Both are natural crates. But the
checks run plain cargo commands from the root, and at a root that is also a package,
`cargo llvm-cov` and `cargo mutants` were measured to see only that root package: code in any
other member would pass the coverage and mutation gates untested.

## Decision

The root `Cargo.toml` is a virtual workspace (`[workspace]`, no package) with three members:

- `crates/ccworld`: the app library and the `ccworld` binary, with its integration tests;
- `crates/term` (`ccworld-term`): everything terminal-specific;
- `crates/json` (`ccworld-json`): ccworld's JSON `Value`, parser and writer.

ccworld depends on term and json; term depends on json. The path dependencies are declared
once under `[workspace.dependencies]` with `version = "0.0.0"`, because `deny.toml` bans
wildcard versions. The lint levels live once under `[workspace.lints]`, unchanged, and every
member sets `lints.workspace = true`.

## Alternatives

- **One crate with modules.** The terminal boundary would rest on review, not the compiler.
- **A root package with members beside it.** Coverage and mutation testing would need
  `--workspace` in the Makefile and scripts, and a missed flag silently drops a crate.
- **Lints copied into each member.** Three copies drift. The guard reports a level loosened
  in an existing manifest, but it does not read a newly created member's manifest, so a new
  crate could start with a weaker copy unnoticed.

## Consequences

Checked on a throwaway commit (one small public function and its test in each member, then
dropped), with the Makefile and scripts untouched:

- `make coverage` wrote `SF:` lines for files under all three `crates/*/src`, and `diff-cover`
  scored lines in each.
- `cargo mutants --list`, without `--workspace`, listed mutants in all three crates.
- `make mutants` on a diff touching only `crates/json` found 4 mutants and caught 4.
- An `.unwrap()` outside tests in `crates/term` failed `make lint` (`clippy::unwrap_used`).
- A 501-line file under `crates/ccworld/src` was flagged by the floor guard (`file-too-long`).

The "Crates in the dependency tree" row of CONSTRAINTS.md counts external crates only; the
workspace's own path crates are not in it, and it stays at 0. The release binary is still
`target/release/ccworld`.

`crates/ccworld/tests/workspace.rs` enforces the opt-in: every directory under `crates/` with
a manifest is a member, and every member's `[lints]` table holds exactly `workspace = true`
with no `[lints.*]` table of its own. The guard already reports a deleted or weakened test.

Until the first code imports term from ccworld, or json from term, cargo prints an
`unused_dependencies` warning for that line. This is accepted until those imports land in
the second wave of tasks; the warning is not suppressed.

`testutil::TempDir` is the same file in the app and term crates, because a test-only module
cannot cross a crate boundary. Revisit if a crate boundary starts forcing more duplicated
code than that, for example with a shared dev-dependency crate.
