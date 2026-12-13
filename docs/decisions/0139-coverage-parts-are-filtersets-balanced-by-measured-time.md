# 0139. The coverage parts are filtersets balanced by measured time, the last one the complement

Date: 2026-12-12
Status: accepted; supersedes the split by position of 0109; its lists are superseded by 0140

## Context

`--partition count:k/3` gives each part a third of the tests by number, not by time, and part 1
also runs the node tests and `check-static`, 29 to 36 s in two job logs. It was the slowest: from
the test times of a whole run on one runner (job 150871185298), the three lists of an earlier
run held 285, 227 and 242 CPU seconds.

## Decision

`scripts/coverage-parts.mjs` names the first module of the test names a part takes:

| Part | Filterset | Tests | CPU s |
|------|-----------|-------|-------|
| 1 | A: `gallery`, `ui`, `keys` | 791 | 186 |
| 2 | B and not A: `world`, `bench` | 742 | 252 |
| 3 | not (A or B): everything else | 3,275 | 318 |

A test is in exactly one part whatever A and B match, by the shape of the three expressions;
`scripts/coverage-parts.test.mjs` checks every case. Only `test()` predicates are used, because
nextest refuses a `binary`, `binary_id` or `package` predicate that matches nothing.

The lists were chosen on three processors, since they do not slow every module alike: each part's
tests in seconds on four cores, scaled from the whole run by the logs of one split run and one
more AMD job.

| Processor | Part 1 | Part 2 | Part 3 |
|-----------|--------|--------|--------|
| EPYC 7763 | 47 | 63 | 79 |
| EPYC 9V74 | 59 | 92 | 85 |
| Intel Xeon | 228 | 267 | 274 |

With part 1's other checks, the slowest part is expected to end about 10 to 25 s sooner than
under the count split when the three runners have the same processor. When only the runner of
part 2 or 3 is a slow one, it now has more to do and ends up to about 20 s later. None of this is
measured in CI.

## Alternatives

- `--partition slice:` or `hash:`: even by number or at random, and blind to part 1's other work.
- A list of tests with their times, or a plan job that reads the last run's times: more to keep
  and to fail, for seconds.
- A third of the test time to each part: part 1 would stay the slowest by its other checks.

## Consequences

The lists go stale and nothing fails when they do. A renamed or new module's tests go to the last
part, as does everything new outside the named modules, so part 3 grows and the parts drift apart:
the run gets slower and no test is missed. A part that matched no test at all would fail, as
nextest does by default; that takes every name in its list going at once. Read the times again
when one part is often the last by more than half a minute, when the node tests or
`check-static` leave part 1, or when the parts move to another processor architecture.

The first CI run has to show what no local check here did: that nextest accepts the three
expressions, that the three run counts add up to the suite, and that `merge-lcov` still finds the
parts measured the same lines.
