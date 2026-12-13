# 0109. Coverage runs in three parts and is judged on their sum

Date: 2026-12-11
Status: accepted; supersedes the rejection of splitting in 0103; its split by position is superseded by 0139

## Context

With nextest (0103) the `full-checks` job still took 5.5 to 17.5 minutes. Its coverage tests
took 183 s on an AMD EPYC 9V74 runner (job 149827913338) and 637 and 679 s on Intel Xeon
6975P-C ones (149807442265, 149804046712), after a 100 to 108 s instrumented build. The goal
is 10 minutes for every check of a pull request, and CI does not let a run choose its processor.

## Decision

`full-checks` is three jobs on a pull request and the weekly run, and one on a push to `main`,
which no one waits for. Part k runs `cargo llvm-cov nextest --partition count:k/3` and
uploads its LCOV report; part 1 also runs the other checks. `check-full`, still the required
check, merges the reports with `scripts/merge-lcov.mjs`, applies the same `diff-cover` line as
`make coverage`, and fails unless every part passed. The merge refuses a missing part, and
parts that did not measure the same lines and functions. `make coverage` runs whole, as before.

## Merged equals unsplit

One tree, one machine (macOS), the whole suite against its three parts:

| | whole | merged parts |
|-|-------|--------------|
| lines covered | 32,979 of 33,217 | 32,979 of 33,217 |
| functions covered | 7,729 of 9,563 | 7,729 of 9,563 |
| `diff-cover` over a 1,075-line change | 26 missing, 97% | 26 missing, 97% |

The measured lines and functions were the same sets and none differed in covered or not. The
4,359 tests ran 1,462, 1,452 and 1,445 to a part, none twice and none left out.

## Alternatives

- Two parts: from the logged test times, 389 to 415 s of tests for the slower part on a slow
  runner; three parts 229 to 264 s. A fourth gains little and takes another of the 20 jobs.
- Merging the raw profiles: needs the instrumented binaries again in the merging job.
- Giving `diff-cover` the three reports: it would pass over a part that is not there.

## Consequences

Two more runners a pull request run, and each part builds the instrumented tests. Expected on a slow runner,
not yet measured in CI: about 7 minutes for the slowest part instead of 14. A new test goes
into a part by its position, so no list needs keeping.
