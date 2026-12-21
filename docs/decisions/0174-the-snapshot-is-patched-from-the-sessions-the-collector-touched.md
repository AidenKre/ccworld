# 0174. The snapshot is patched from the sessions the collector touched

Date: 2026-12-20
Status: accepted

## Context
With sessions working, the token worker sends the screen a snapshot every two seconds. Each
was a fresh copy of every session's totals: 12,000 sessions, a few of them changing. On the
benchmark fixture (680x200, two sessions working) the copy and what follows it were a
measurable part of a working session's CPU, which sits about 16M E-cycles/s above an idle one.

## Decision
The worker keeps the last two snapshots. The collector names each session whose totals or
label it changed (`Touched`), and the next snapshot is made by patching the older copy with
those sessions. When the screen still holds the older copy, or a quarter of the sessions
changed, a whole copy is made. Every code path that changes a session in the history must
mark it, or the screen shows the old total until the next whole copy. After 30 s without a
send the spare copy is let go, so a quiet process holds no more than before.

## Alternatives
A whole copy at each snapshot, as before: simpler, and it costs what the Context says.

## Consequences
Screens at 680x200, working, same binary pair (stack with and without this change, 3 copies
each, two runs): E-cycles/s -7.5% +-2.1 and -6.5% +-3.1, instructions -6.8% +-1.2. Working
footprint rises by about 1.2-1.7 MB on the fixture (20,000 transcripts, 12,000 sessions)
while sessions send; the spare copy is let go 30 s after the last send. A new change to the history that forgets to
mark its session is missed; the tests compare the patched copy with a whole copy after every
random edit.
