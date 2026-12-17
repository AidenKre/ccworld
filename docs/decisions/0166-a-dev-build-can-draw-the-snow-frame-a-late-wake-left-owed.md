# 0166. A dev build can draw the snow frame a late wake left owed

Date: 2026-12-17
Status: accepted

## Context

The CPU benchmark pins each copy to the efficiency cores with a background `taskpolicy`.
Every background class (`-b`, `-c utility`, `-c background`) delays timer wakes enough that
the wait for the snow frame, 100 ms after a tick, ends after the next tick fell due. The
frame is then dropped (docs/decisions/0123), so a pinned copy drew 0.0-0.2 snow frames a
second where an unpinned one drew 5.0. The benchmark could not see anything on the
snow-frame path, and the same binary with the owed frames drawn costs about 6% more.

## Decision

In a dev build, `CCWORLD_SNOW_CATCH_UP=1` makes the loop draw a snow frame whose time has
passed before the tick that fell due, at the frame's own moment. Nothing changes without
the variable, and a release build has no such variable.

## Alternatives

A different `taskpolicy` flag has the same delay. Unpinned copies read the same work as a
mix of efficiency and performance cycles, which is placement noise. Measuring the snow
path alone with `bench` leaves the rest of the loop out.

## Consequences

Both arms of a benchmark of the snow-frame path must run with the variable. A copy with it
draws the same frames as a window at full speed, so its cost is the real one.
