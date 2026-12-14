# 0149. The long-running program restarts itself once to save memory on macOS

Date: 2026-12-13
Status: accepted

## Context
macOS's allocator keeps freed pages dirty. With `MallocSpaceEfficient=1` in the environment the
footprint was, two copies each side by side on the same saved state, main 5a78a370, M4 Pro,
1 MB = 1,000,000 B: at 680 x 200 over an hour, mean 26.1 and 26.4 MB to 17.3 and 17.4, p99 31.3
and 33.3 to 17.3 and 17.5, CPU 2.62 and 2.42% to 2.83 and 2.45%; at 144 x 48 over ten minutes,
mean 14.6 and 14.5 MB to 6.8 and 6.7, p99 18.0 and 18.7 to 6.8 and 6.8, CPU 1.41 and 1.40% to
1.53 and 1.74%. The live bench at 680 x 200 retired 6% more instructions over its first minute
in all three pairs, about 4% after the first ten seconds. The allocator
reads the variable only as a process starts. It is not listed in `man malloc`, so a macOS
update may change or drop it. Part of the gain is accounting: the freed pages become
reclaimable, which `phys_footprint` does not count, and the system takes them when it needs
memory.

## Decision
On macOS the fleet view and `bench --live` replace themselves once, with `exec` and so under the
same pid, with `MallocSpaceEfficient=1` and a mark, `CCWORLD_SPACE_EFFICIENT=1`, that stops a
second time. A setting the person made, to any value, is left alone and nothing is replaced.
Children of ccworld get neither variable when ccworld set them.

## Alternatives
- Ask the allocator from inside the program: needs `unsafe`, which is forbidden.
- Set the variable in a launcher or shell alias: the saving would depend on how ccworld is
  started.
- `MallocLargeCache=0`: it saved less (about 15 MB mean against 27 in the live bench).
- A second allocator: a dependency, with no better saving expected.

## Consequences
The start takes one more `exec`, a few milliseconds. `hook`, `statusline` and the other short
commands pay nothing. Every new place that starts a process has to go through
`ccworld_term::without_hidden`, or clear its environment. If the exec fails the program runs on
without the setting. Revisit if macOS stops honouring the variable, if the CPU cost grows, or
if the footprint with it is no longer clearly lower.
