# 0010. CI splits mutation testing across four runners and judges the sum

Date: 2026-12-03
Status: accepted; the fixed count of four shards is superseded by 0012

## Context

CI's required job `check-full` ran mutation testing of the change on one 4-vCPU runner,
where `scripts/mutation-gate.mjs` runs two mutants at a time. On 2026-12-03 that managed
about 300 to 450 mutants before the job's 60-minute limit: a 593-mutant change and a
313-mutant change both timed out with no score, and three more runs failed late. Every
fix-up push repeats the whole run.

## Decision

A `mutants` matrix job runs `cargo mutants --shard k/4` on four runners (`fail-fast: false`),
through `make mutants` with `MUTATION_SHARD=k/4`. Each shard records its caught, missed,
timeout and unviable counts, its missed mutants and a hash of the diff it tested, and uploads
the record. `check-full` needs the matrix, runs even when a shard failed, and its `make
check-full` sums the records (`MUTATION_SHARDS_FROM`) and applies the same 80% rule with the
same output. A missing record, a record of another diff, or a shard that did not finish fails
`check-full`; it is never read as "nothing to mutate". A local `make check-full` sets neither
variable and runs the whole change on one machine, as before.

Expected wall time for a 600-mutant change: 150 mutants per shard at the measured 5 to 7.5
per minute is 20 to 30 minutes, plus a few minutes of setup per shard and about 5 minutes for
the rest of `check-full` afterwards, so 30 to 40 minutes against the earlier timeout. A shard
reaches its own 60-minute limit at roughly 1,200 mutants.

## Alternatives

- Raise the job timeout. The wall time still grows with the change, one runner does all of
  it, and every fix-up push waits that long again; a two-hour gate is a gate people route around.
- Lower the 80% threshold or mutate less. That weakens the bar to fit the runner, which
  CONSTRAINTS.md forbids, and a timed-out run gives no score at any threshold.
- Larger runners. They cost money and are the owner's choice; sharding works on the free ones
  and composes with them later.
- Mutation testing only after merge. Then the gate no longer guards `main`.

## Consequences

A run uses five Linux runners instead of one, and each shard builds the tree and runs the
baseline tests itself. The 80% rule, the required check name and the local command are
unchanged. If the shards' setup comes to dominate, or a shard nears its limit, change the
shard count in `ci.yml`; the sum adapts because each record names how many shards there are.

## The guard asks cargo which dependencies were added

The same change stops the floor guard reporting the workspace's own crates as added
dependencies. A hand-written TOML reader for that was fooled in review, again and again, by
text that looked like `path = "..."`: a comment, another key's string, a multi-line string.
The guard now runs `cargo metadata --no-deps --offline` on the working tree and on the base
tree (unpacked with `git archive` into a temporary directory), and compares each package's
dependencies by name, rename, kind, target, source and path. A dependency is the workspace's
own only when cargo gives it no source and its path lies inside the repository; every other
addition is reported. If cargo cannot read either tree, every changed manifest is reported.
It takes about 0.2 s, and only when a `Cargo.toml` changed. A path is judged by where it
really leads, so a link inside the repository to a crate outside it is reported.

`[patch]`, `[replace]` and `.cargo/config` do not show in that metadata. CI builds with
`--locked`, so every crate built is in `Cargo.lock`: when the lock changes, each package new
there that is not a workspace member is reported, as is a lock deleted or unreadable. Any
`.cargo/config` or `.cargo/config.toml`, new or edited, is reported as a checker change.

Considered instead: a fuller TOML parser in the script (it would still be ours to get
wrong, and would not resolve `workspace = true` the way cargo does); a TOML library (a new
dependency for a check script); `cargo tree` (it needs the registry, so it fails offline).
Nothing reports a crate named only in `[workspace.dependencies]` until a member uses it; such
a crate is not in the build, and cargo-deny does not see it either.
