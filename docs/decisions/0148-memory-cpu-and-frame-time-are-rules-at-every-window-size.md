# 0148. Memory, CPU and frame time are rules at every window size

Date: 2026-12-13
Status: accepted

## Context
The memory budget (issue 309) was in the bench but not in CONSTRAINTS.md. Frame time was
limited to 10 ms at the 99th percentile. Copies of the app run for an hour on main f9ab3497
held a mean of 13.3 to 14.2 MB at 144 x 48 and 26.0 to 26.1 MB at 680 x 200, where the CPU was
2.8 to 3.0%. The live bench with 20 sessions had a tick p99 of 16.2 to 16.8 ms at 680 x 200
and no late tick in 598: a frame has 100 to 200 ms.

## Decision
The owner's, 2026-12-13. The p99 of a frame is at most 15 ms, not 10. The memory budget and
the 2% of CPU are written down as rules for every window size, with 680 x 200 as the size to
work against. A performance figure is recorded with its window size, and memory and CPU
together.

The targets are for a MacBook Pro with the Apple M4 Pro chip (12-core CPU, 16-core GPU,
24 GB), the machine the figures above were measured on. ccworld itself computes on the CPU
only; the GPU draws the terminal's window and is not in any of its figures.

## Alternatives
- Keep 10 ms: CPU is frame time times frame rate and has its own limit, so the tighter p99
  bought nothing a person sees, and it rules out keeping less of the picture in memory.
- A memory budget for each size: the owner wants one number, proven at the hard size.
- Fail CI on these now: memory and CPU are over at 680 x 200, so every pull request would fail.

## Consequences
A change may trade a longer slow frame for memory, but not for CPU. The mean of a frame stays
under 3 ms; at 10 frames a second the 2% of CPU allows 2 ms, so CPU is the tighter of the two.
The rules stay under "Decided, not yet enforced" until they are met and the bench runs in CI
(issue 316).
