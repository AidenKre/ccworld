# 0153. Focus checks ask start times only for pids kitty does not list in place

Date: 2026-12-14
Status: accepted

## Context

While a session is Done, the focus check runs once a second, and each one started `ps` to
read the start times that tell a reused pid apart (macOS has no `/proc`). A finished session
can stay Done for hours. On copies of a real 144 x 47 run, all the programs ccworld starts
used 0.4% of a core over about 36 s, 2.1% over 45 s and about 4.4% over 600 s; the figure
moves with the sessions' state. In the first run about 90% was estimated to be these calls;
their share in the other two was not measured. Each check already asks kitty for its `ls`,
which lists the processes in every window.

## Decision

The kept environment answers for a pid while the `ls` of its instance lists the pid in the
window it names, or in any window when it names none or the main socket is used, where
window ids are dropped. A new process that has taken the pid and is listed there gets the
same answer. At the first pid not borne out so, the start times are read as before, in one
call for all, and each such pid's environment is read again if its time changed. Pids are
taken in order, one at a time, so that instances are asked in the order they were: a hung
one costs only the pids after its own. Only the instance a pid is finally routed to can set
off the backoff.

## Alternatives

- Keep start times for some seconds: a reused pid would be judged by the old environment
  meanwhile, which a person can see.
- Try every kept environment first and read start times for the rest afterwards: it asks
  instances out of pid order, so a hung one can use up the deadline before a healthy one that
  an earlier pid is in.
- Read the start time without `ps`: needs unsafe code or a new dependency.

## Consequences

No `ps` while every asked pid is listed in place. A session under tmux or screen, one not in
the foreground of its window, and one that has exited cost a `ps` a check, as before. That
`ps` now follows the `ls` calls of earlier pids, so slow ones can leave it no time. Each
unlisted pid's environment is then read again, under that read's own deadline, and once more
at the next check: more work and a check that can run over, with the same answers.

The answer can differ from that of reading every start time first in two cases, both of a
pid taken by another process while it is asked about:

- The new process sits in the very window the old environment named, and has
  `KITTY_WINDOW_ID` or `KITTY_LISTEN_ON` set to something other than that window's. It is
  judged by where kitty lists it, not by what its variables say.
- The old environment names a kitty that hangs. That kitty is asked before the start time
  is read, which can use up the deadline, so the check answers for less and checks fall
  silent for a backoff. The environment is then read again, unless no start time was known
  for the pid before either, and then this can repeat while the pid is asked about.

The bench cannot see the saving, since its terminal runs no focus check.
