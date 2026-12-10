# 0086. Mutants run under nextest with line tables, and check-full's checks run beside the shards

Date: 2026-12-10
Status: accepted; adds to 0012 and 0067, whose shard sizes and build settings stand

## Context

A large pull request spent an hour or more in CI. Three costs made up most of it:

- `check-full` waited for every shard, then ran lint, docs, the whole suite under coverage,
  secrets and dependency policy: 765 s and 1,142 s after the last shard in runs 48396446102
  and 48406274299. Only its last step, summing the shards' records, needs them.
- Under `cargo test` a caught mutant ran the whole test binary that held its first failure.
  The lib binary alone takes 26 s at opt-level 1, so almost every caught mutant paid for it.
- The dev profile builds full debug information, which every mutant's rebuild writes and
  links into every test binary, and which no test reads beyond file and line in a backtrace.

Measured on a 4-core machine (as CI's free runners), opt-level 1, incremental:

| | Before | After |
|-|--------|-------|
| A caught mutant's tests (ui/tokens/draw.rs:51, `>=` to `<`) | 23.4, 24.6 s (cargo test) | 1.6, 1.7 s (nextest) |
| The unmutated suite, 3,866 tests | 50.4, 52.3 s (cargo test) | 48.1, 48.4 s (nextest) |
| First build of every test target | 109.3 s (full debug) | 84.4 s (line tables) |
| That mutant's rebuild | 13.8 s | 11.1 s |
| Target directory | 3.0 GB | 1.5 GB |

## Decision

- CI runs `make check-full-checks` (check-full without mutation testing) in a `full-checks`
  job from the start, beside the plan and the shards. `check-full`, still the required check,
  only sums the shards' records and fails unless the plan, every shard and `full-checks`
  succeeded. `make check-full` locally runs everything, as before.
- `scripts/mutation-gate.mjs` passes `--test-tool nextest` to cargo-mutants, and builds with
  `CARGO_PROFILE_DEV_DEBUG=line-tables-only`. nextest runs no doctests; whenever a doc comment
  or doc attribute may hold one, the gate uses `cargo test` instead and says so.

What stays the same: every mutant on the changed lines is tested and scored, no test or
mutant is skipped, sampled or ignored, the timeout rule, the 80% minimum, the shard sizes of
0067, opt-level 1 with debug assertions and overflow checks.

## Verdicts compared

Every 12th of the 1,418 mutants of the batch-1 change (`cargo mutants --shard 0/12
--sharding round-robin` on commit 1a2c7f7), selected by exact name, which also took in two
mutants that share a name with one picked: 121 mutants. Both runs: the same tree, two jobs,
opt-level 1, incremental, the same `--in-diff`, as an unprivileged user (as root, a test
that relies on a read-only directory loops forever).

| | caught | timeout | missed | unviable | score |
|-|--------|---------|--------|----------|-------|
| cargo test, full debug | 97 | 3 | 11 | 10 | 100 of 111 |
| nextest, line tables | 99 | 1 | 11 | 10 | 100 of 111 |

119 mutants had the same outcome. Two (`profile/files.rs:222` and `world/geo.rs:147`) timed
out under cargo test and were caught under nextest, because another test failed before the
hanging one started; the gate scores both outcomes as caught. The missed and unviable
mutants were the same ones. A mutant that grew a test process to 13 GB was killed by the
kernel in both runs and counted caught; CI's 6 GiB cap makes it abort instead, also caught.

Time: 55.3 s a mutant before, 37.2 s after (6,693 s and 4,504 s for the 121, baselines
left out). A caught mutant's phases: build 62.6 s to 46.5 s, tests 48.1 s to 27.0 s, means
with two jobs sharing four cores. A missed mutant's tests rose from 81.4 s to 90.1 s, its
full run now overlapping the other job's more.

## Alternatives

- Shorter tests: the slowest (the gallery tests, 12 to 14 s at opt-level 1) render every
  entry, one of them twice to prove rendering is deterministic. Doing less would weaken what
  they assert. Not done.
- `--test-workspace=false`: already cargo-mutants' default here; it tests the mutant's package.
- Debug information off entirely: line tables cost little more and keep backtraces readable.
- Another linker (mold): not measured; the toolchain already links with rust-lld.
- Reusing a cached target directory in the shards (`--copy-target`): rust-cache keeps only
  dependency artifacts, built at another opt-level, so the shard would rebuild anyway.

## Consequences

A run saves `check-full`'s 12 to 19 minutes, and a shard about a third of its mutant time
(about 11 minutes of a 36-mutant shard at the rate above), twice when 40 shards run in two
waves. `full-checks` takes one more runner for about 15 minutes at the start of a run.
`cargo-nextest` is a new tool for anyone who runs `make pre-push`. A test that needs another
test's process state would behave differently under nextest; none does today, and such a
test is fragile under cargo test's parallel threads too. Revisit the shard size of 0067 once
CI logs show the new rate.
