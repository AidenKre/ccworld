# 0116. The live bench runs each window size in its own process

Date: 2026-12-11
Status: accepted

## Context
Goal 2 of issue 309 holds the memory footprint at every window size. macOS gives freed pages
back late (a run at 272 x 80 stayed at its peak for 19 s), so a second run in one process would
be charged with what the first one freed.

## Decision
`ccworld bench --live SECS --size COLSxROWS` is a live run at one benched size and nothing
else. `ccworld bench --live SECS --all` makes the usual run at 272 x 80 and then starts this
program once per other benched size, taking the footprint and tick figures from its `--json`.
Every size without a figure is printed as not measured. A run without `--all` measures
272 x 80 only, which keeps it a minute long.

## Consequences
`--all` takes the seconds asked for once per size. The figures of the other sizes are judged
from one run each, also under `--check`.
