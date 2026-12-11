# 0103. Coverage runs the tests under nextest, one process per test

Date: 2026-12-11
Status: accepted; extends 0087 (the mutation gate already runs under nextest)

## Context

`make coverage` ran `cargo llvm-cov` (cargo test): the 3,123 lib tests in one process on
four threads. The same code took very different times on CI's `full-checks` runners:

| Run | Runner | Lib tests under coverage |
|-----|--------|--------------------------|
| 48704364137, 48701402463, 48683253584 | Azure | 627, 572, 621 s |
| 48688843036, 48674652523 | Azure | 777, 759 s |
| 48699224244, 48700784534, 48671998500 | AWS | 1,669, 1,701, 1,640 s |
| 48710821908 (opt-level 1) | AWS | 1,584 s |
| 48687532529 | Azure centralus | cut off by the 30 minute limit |

Without coverage the same suite is not slow on those machines: the mutation gate's unmutated
baseline under nextest took 67 s on an AWS runner (job 149712053058) and 84 s on an Azure one
(job 149699839518). Opt-level 1 saved only 4%, which suggests the time goes to memory, not
to computing. Instrumented code adds to one shared counter per code region; four threads
running the same hot drawing code keep moving those counters' cache lines between cores, and
how much that costs depends on the processor.

## Decision

`make coverage` runs `cargo llvm-cov nextest`, so each test has its own process and its own
counters. `LLVM_PROFILE_FILE_NAME=ccworld-%8m.profraw` makes those processes merge into eight
profile files per binary, instead of the default one file per process (over 3,000 files, of a size
not measured). The `full-checks` job prints the runner's processor.

The same tests run and the same lines are counted. Doctests were never run or counted by
`cargo llvm-cov` here, so nothing is lost. Hit counts can differ, because per-test set-up
now runs once per test; the 80% gate reads only whether a line was hit.

## Alternatives

- Fewer test threads: less contention, less parallelism; no better on a fast runner.
- Atomic counter updates: these make contention worse, not better.
- Splitting the job: halves each part's time but still 2.5 times slower on a bad runner,
  and builds the instrumented tests twice.
- Raising the timeout: not allowed.

## Consequences

`make coverage` needs `cargo-nextest`, as `make pre-push` already does. A test that relies
on another test's state in the same process would behave differently; 0087 already requires
that none do. Contention as the cause is inferred, not measured: if a run under nextest is
still slow, compare the printed processors of a slow and a fast run first.
