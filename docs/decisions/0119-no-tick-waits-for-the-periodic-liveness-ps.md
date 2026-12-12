# 0119. No tick waits for the periodic liveness `ps`

Date: 2026-12-11
Status: accepted

## Context
Where there is no `/proc`, liveness is one `ps` every 10 s, and the tick that asked waited for
it: 30 to 47 ms of `ccworld bench --live` on the owner's Mac (issue 303). That is 2% of all
ticks, so it alone put the tick's p99 over the 10 ms budget.

## Decision
The periodic probe is started on the tick that is due and its answer taken by a later tick
(`Sources::ask_aside`, `sys::start`). A probe forced by a new session file or a `SessionEnd`
is still waited for, so a session appears and leaves on the same tick as before.

## Alternatives
A thread that runs `ps`: another thread and channel to hold for the same effect. Asking the
system without a child: `unsafe` is forbidden and the crate takes no `libc` (record 0108).
Making the forced probes aside too: a new session would be drawn a tick late.

## Consequences
A process that died without a `SessionEnd` leaves the picture one tick (200 ms) later than
before, on top of the up to 10 s the period already allows. A tick that forces a probe still
waits for `ps`; there is one for each session that starts or ends, far under 1% of ticks.
Whoever holds a `sys::Started` owns the child: dropping it kills and reaps it.
