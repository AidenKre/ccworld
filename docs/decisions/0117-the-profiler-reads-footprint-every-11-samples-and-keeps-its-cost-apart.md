# 0117. The profiler reads the footprint every 11 samples and keeps its cost apart

Date: 2026-12-11
Status: accepted

## Context
Goal 2 of issue 309 needs mean, median and p99 footprint from a real run, and the profiler
recorded resident memory only. On macOS the footprint comes from `/usr/bin/footprint`
(0108): one call retired about 105 million instructions and took under 10 ms (Apple M4 Pro),
about what the whole app retires in two seconds.

## Decision
- Where it takes the program, the footprint is read every 11 samples, about 330 times an hour.
  Eleven is odd so that thinning, which drops every second old sample, takes every second
  reading and not all of them. Where `/proc` has it, every sample reads it.
- A sample that read it carries `footprint`. The time of a call that started the program is
  kept out of `self_wall_us`, in `self_footprint_wall_total_us`: the report takes `self_wall_us`
  off the process's CPU, and the wait for another program would make the CPU read lower than it
  is. What starting the program costs the process stays in its CPU figures.
- The report weighs each reading by the time since the reading before, gives mean, median and
  p99 of the footprint as measured, with the profiler in it, and judges them against the
  budgets of issue 309.

## Alternatives
- Every sample: 330 million instructions every 3 seconds, several times the app's own.
- Taking `self_rss_est` off the footprint: it is a high-water estimate of buffers, and taking
  too much off would make the footprint read better than it is.

## Consequences
A peak shorter than 11 s can be missed, which `bench --live`, reading every second, is there to
catch. The program's own CPU is in no CPU figure.
