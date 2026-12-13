# 0129. The unmutated tree is proven once for all mutation shards

Date: 2026-12-12
Status: accepted

## Context
Each mutation shard built and tested the unmutated tree before its first mutant: 76 s of build and
103 s of tests, the mean of 97 shards, in every one of up to 40 jobs. A shard still has to build the
tree once, but it has no use for those tests. cargo-mutants also took the
timeout of a mutant's tests from that run, five times its test time: at most 724 s in 250 CI runs
(1,118 shards). A mutant that made one test loop held its shard for that long.

## Decision
CI shards run with `--baseline=skip --timeout 900`, and one job, `mutants-baseline`, runs the
unmutated tree for them: a copy made as cargo-mutants makes it, each mutated package built and
tested with a mutant's commands, `ci` profile (Cargo.toml, shared with coverage), environment,
nextest config and memory cap. `check-full` requires it. Under nextest, a test still running after
120 s is ended and counts as a failure.

Another runner passing the tree says nothing about a shard's own, so each shard then confirms its
catches. The first failed test in each caught mutant's log runs again on the unmutated
tree, with the mutants' profile, environment, memory cap and nextest config, and a failure or a
timeout there fails the shard, naming the test. It builds in a scratch directory cargo-mutants left
(`--leak-dirs`), once every file there equals the checkout's, and otherwise in a fresh copy. Where
a mutant's test cannot be named (no status line, or `cargo test`), or a named test is not seen to
pass, the whole unmutated suite runs instead. So it does when a mutant's whole run timed out: the
tests its log names were only the ones running when it was killed.
The profile has no debug information: no test reads it, and it took a coverage part's compile from
74 s to 65 s. This replaces the line tables 0087 kept for backtraces.

## Rules this sets
- 900 s stays at least 1.1 times the largest timeout cargo-mutants would have set itself. A shorter
  one raises the score, because a timeout counts as caught.
- `mutants-baseline` fails when a package's tests take over 450 s. Raise both together, never the
  limit alone.
- What changes how a mutant is built or tested (flags, environment, config, runner) changes in the
  gate, which both runs use, or in both CI jobs. The job mirrors `src/cargo.rs` and
  `src/copy_tree.rs` of cargo-mutants 27.1.0; read them again when the pinned version moves.
- A local run (`make pre-push`) keeps its own baseline.

## Alternatives
- A baseline in every shard: about 100 s more in each, some 25 runner-minutes a pull request.
- A timeout per processor model: tighter, but a table to keep, and the per-test limit already ends
  the common hang.

## Consequences
A test that always fails on one shard's runner fails that shard. One that fails now and then, or
only while a second job loads the runner, can still pass its confirmation and leave a mutant looking
caught. The confirmation costs each shard an incremental build and its catching tests; a whole suite
where it falls back. A shard that could judge none of its mutants proves the tree on its own runner
before it records. A mutant that only makes
one test take over 120 s now counts as caught. The limit does not reach the `cargo test` fallback
for doctests, where only the 900 s applies.
