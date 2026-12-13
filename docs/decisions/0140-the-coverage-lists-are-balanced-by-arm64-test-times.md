# 0140. The coverage lists are balanced by arm64 test times

Date: 2026-12-12
Status: accepted; supersedes the lists of 0139

## Context

0139 chose its lists from x64 times and says to read them again when the parts move to another
processor architecture. Pull requests now run them on arm64 (0130). The times here are each
test's, from the job logs of three attempts of run 49055444616, which split by count. Four tests
at a time, taken in name order, gives each part's measured test time within 1 s.

On those times the lists of 0139 put 387, 514 and 476 CPU s on the parts. Part 1 would still end
last, at about 146 s of tests and other checks, against about 152 s for the count split.

## Decision

The filtersets of 0139 stay, with these lists:

| Part | Modules | Tests | CPU s | Test seconds |
|------|---------|-------|-------|--------------|
| 1 | `bench`, `commands`, `keys`, `ui` | 767 | 380 | 96 |
| 2 | `case`, `drawn`, `world` | 730 | 505 | 127 |
| 3 | everything else | 3,303 | 494 | 127 |

Part 1 also runs the node tests and `check-static`, about 32 s more than the others do before
their build.

The runners are not one processor: of the nine jobs, six were Neoverse N2 and three Neoverse V3.
The same count parts took as long on either to within 6%, over these and the arm64 jobs of three
attempts of run 49038026493, on an older tree. The build took about 37 s on V3 and 60 s on N2. Which part gets which is not
chosen here, so the lists do not allow for it.

The slowest part is expected to end about 17 s sooner than with the lists of 0139 and about 22 s
sooner than the count split. Neither is measured in CI.

## Alternatives

- Keep the lists of 0139: about 17 s slower at the slowest part.
- Lighten part 3, which takes every new module: any split that does so gives the slowest part
  more, so it saves nothing until part 3 has grown.

## Consequences

As in 0139. Part 3 starts level with part 2, so new modules make it the last one first.
