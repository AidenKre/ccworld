# 0116. The macOS and coverage builds leave out local ThinLTO

Date: 2026-12-11
Status: accepted; extends 0111 from the mutants to `test-macos` and coverage

## Context

Every check of a pull request should finish within 10 minutes. `test-macos` is a build of 102 to
217 s and then 100 to 175 s of tests; a coverage part builds for 97 to 147 s before its tests. Both
build at opt-level 1, where rustc by default also optimises across a crate's codegen units (local
ThinLTO), which 0111 turned off for the mutants.

One Mac, not incremental, as CI builds:

| | default | `lto = "off"` |
|-|-|-|
| clean test build, 3 jobs, wall | 53.6, 53.5 s | 41.8, 41.8 s |
| the same, CPU | 159, 159 s | 120, 120 s |
| tests as `test-macos` runs them | 23.5, 23.6 s | 24.5, 24.4 s |
| coverage build | 36.8, 38.5 s | 28.7, 29.6 s |
| coverage tests | 92.0, 93.3 s | 89.5, 89.8 s |
| lines covered | 33,531 of 33,775 | 33,531 of 33,775 |

No line differed between covered and not, and all four runs covered 8,036 of 9,777 functions.

## Decision

`test-macos` sets `CARGO_PROFILE_DEV_LTO=off` for the job, and `make coverage` and
`make coverage-part` set it beside their opt-level. The same tests run with debug assertions and
overflow checks on, and the 80% minimum is as before. `test-macos` also prints its processor, as
`full-checks` does, so that a slow run can be told from a fast one.

## Alternatives

- A fourth coverage part: from the logged test times of two whole runs on slow Intel runners, the
  slowest part goes from 240 and 253 s to 263 and 232 s, because heavy tests sit together by name.
  Five parts would give about 170 s, but 15 shards, 5 parts and macOS are over the 20 jobs.
- LLVM's counter promotion (`-do-counter-promotion`): the same lines covered, no faster here.
- Running the long tests first: a slow part's wall time already equals its tests' time divided
  by its 4 threads.

## Consequences

Not yet measured in CI. Expected: 20 to 45 s off `test-macos` and about 20 to 30 s off each
coverage part. It does not bring every pull request within 10 minutes: a coverage part on an Intel
runner still takes up to 9, and GitHub has kept a macOS job waiting 5 to 6 minutes with no other
macOS job of the account's running.
