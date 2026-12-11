# 0108. Memory is judged by footprint, read with the system's own tool

Date: 2026-12-10
Status: accepted

## Context
The owner's memory budget (issue 309) is for the footprint, the "Memory" column of Activity
Monitor, not resident size, which also counts reclaimable and file-backed pages. The
standard library gives neither, `unsafe` is forbidden and the crate takes no `libc`.

## Decision
`ccworld bench --live` reads its own footprint once a second: on macOS the `phys_footprint`
line of `/usr/bin/footprint`, on Linux `RssAnon` + `VmSwap` of `/proc/self/status`. It judges
mean and median under 15,000,000 B and p99 under 20,000,000 B. The live run is made before
the other measurements, whose memory the process would still hold.

`ps` was not enough (resident size only), `top` rounds and `vmmap` takes 0.3 to 0.5 s a
reading, and a crate that calls `proc_pid_rusage` would be a new dependency.

## Consequences
The macOS and Linux figures are close in meaning but are not one measure. The tool is started
between two ticks, which adds a little to the CPU share the bench reports.

The CPU share and the footprint err upwards. The writes of a busy run are counted as the
app's, since the standard library has no per-thread CPU time. Where the liveness probe starts
`ps`, the whole time of each call is added, since macOS gives no CPU time of a child without
`libc`. In the first second the footprint is read at every wait and the largest reading is one
sample.
