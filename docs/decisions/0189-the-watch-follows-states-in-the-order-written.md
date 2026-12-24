# 0189. What happened is told from the logbook's lines in the order they were written

Date: 2026-12-23
Status: accepted

## Context
The watch says how long each session waited, from the logbook (0188). A line carries the time its
state began, which can be earlier than the line ahead of it: a hook's or a transcript's time
against a state ccworld could only stamp as it saw it. Sorted by time, such a pair swaps, and a
session that is waiting reads as working.

## Decision
A session's states follow each other in the order of the lines; a line's time says only when its
state began. `Logbook::written` gives the entries in that order, with each plan limit's reset,
and `read` keeps giving them by time. A state whose time is before the one it follows ends that
one at once, so a wait never counts backwards.

## Alternatives
- **Sorting by time.** What `read` does; wrong for exactly the pairs above.
- **The writer raising a time to the one before it.** It would lose when a state began, and old
  files would still need the rule.

## Consequences
Anything else that tells a session's history, a replay included, reads in written order and may
see time step back between two lines of one session.
