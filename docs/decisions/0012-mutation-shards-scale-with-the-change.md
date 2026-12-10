# 0012. Mutation shards scale with the change, and each mutant builds incrementally at opt-level 1

Date: 2026-12-03
Status: accepted; supersedes the fixed shard count of 0010; its 60 mutants a shard and 16 shards
superseded by 0067

## Context

0010 split mutation testing across four fixed shards and expected about 7.5 mutants a minute
per shard. Pull request 2 (about 600 mutants, mostly drawing code) measured far slower on the
free 4-vCPU runners. Each mutant took 13 to 16 s to build and 36 to 40 s to test, two at a
time. The baseline test run took 12 to 27 s, depending on the runner. Shards 1 and 3 finished
149 and 146 mutants in 48 and 36 minutes. Shards 0 and 2 were cut off at the 60-minute job
limit, so `check-full` reported "shard 0 of 4 has no record" and the change had no score.
More changes of that size are coming.

Most of the time was in the tests: the gallery test, which renders every animation to GIF in
an unoptimised build, takes 10 to 13 s on its own. Also, `Swatinem/rust-cache` sets
`CARGO_INCREMENTAL=0` for the job, so every mutant recompiled the whole crate from scratch.
Measured locally on that change's tree, with 4 build jobs:

| Setting | Rebuild after one mutation | Gallery test | First build |
|---------|----------------------------|--------------|-------------|
| as in CI (incremental off, opt-level 0) | 3.7 to 4.0 s | 13.0 s | 4.9 s |
| incremental on | 0.9 to 1.0 s | 12.7 s | 5.3 s |
| incremental on, opt-level 1 | 1.0 to 1.1 s | 1.3 s | 17.1 s |
| opt-level 1 alone | 13.9 to 16.9 s | 1.1 s | 18.6 s |

## Decision

- A `mutants-plan` job runs `node scripts/mutation-gate.mjs --plan`. It lists the change's
  mutants with `cargo mutants --list --json` (this builds nothing) and emits one shard for
  every 60 mutants, from 1 to 16. The `mutants` matrix runs those shards. `check-full` still
  sums the records, and every record still names how many shards there are.
- `mutation-gate.mjs` runs cargo-mutants with `CARGO_INCREMENTAL=1` and
  `CARGO_PROFILE_DEV_OPT_LEVEL=1`, in CI and locally. Opt-level 1 keeps debug assertions and
  overflow checks, so the tests check the same behaviour, only sooner.
- When shards are missing, `check-full` names every one of them as a job, `mutants (k)`, and
  says that a shard cut off by its time limit leaves no record.

What stays the same: every mutant on the changed lines is tested and scored, with no sampling
and no excluded files; the 80% minimum; the free hosted runners; the required checks
`check-full` and `test-macos`.

## Alternatives

- Keep four shards and raise `timeout-minutes`. The wall time would still grow with the change.
- `--test-workspace=false`, so that a mutant runs only its own package's tests. That saves
  about 3 s a mutant on this change. But a mutant in `term` that only the app's tests catch
  would count as missed, so the score would change. Not done.
- Skipping doctests (`-- --all-targets`). No crate has a doctest yet, so it would save little,
  and it would quietly drop tests added later.
- `--baseline=skip` with a fixed `--timeout`. It saves one build and one test run per shard,
  but a fixed timeout would have to be tuned by hand as the tests change.
- Round-robin sharding. Slicing, the default, keeps mutants of the same function on the same
  runner, which is what incremental builds reuse.
- Larger or self-hosted runners: ruled out by the owner.

## Consequences

A 600-mutant change runs on 10 shards of 60 mutants. Even at the slowest rate measured before
this change (24 s a mutant), a shard finishes in under 30 minutes. With the faster builds and
tests it should take well under that. Each shard's first, unmutated build is slower at opt-level 1 (12 s more locally).

A change with more than 960 mutants gets bigger shards, because the count stops at 16. At the
old rate, 60 minutes is about 150 mutants a shard, so the limit falls near 2,400 mutants.

The plan job adds about a minute before the shards start. A large change uses up to 16 of the
account's 20 concurrent runners, so other pull requests queue behind it.

If the shards' timings in CI show the build or the tests dominating again, revisit
`PER_SHARD` and the build settings in `scripts/mutation-gate.mjs`.
