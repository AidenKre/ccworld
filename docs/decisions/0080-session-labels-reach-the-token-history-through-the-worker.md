# 0080. Session names and the keeper mark reach the token history through its writers

Date: 2026-12-10
Status: accepted

## Context

The token history file (docs/decisions/0045) has a name and a keeper flag for each session,
but only the folder was ever written. A session's display name and which session is the
keeper are known only to the app's fleet (the keeper's launch record, docs/decisions/0043)
and to the keeper's own hook; the history is written only by the worker thread and the
keeper's hook, each under the history's lock. Once a session ends, the table has nothing to
name it by but what was saved.

## Decision

The app gives the worker the labels of its live sessions (the name the table shows, and the
keeper mark) over a channel beside the snapshots, and only when they differ from the last
ones given. The worker keeps the newest and, at every locked pass, merges them into the
sessions the history already holds: a name that is empty never replaces one, the keeper mark
is never taken off, and a session with no totals is not added. A merge that changes nothing
leaves the file alone; one that does is saved like new totals, within the save spacing. The
keeper's `UserPromptSubmit` hook marks the session its payload names in the same way.

## Alternatives

- **The worker reading the fleet itself.** It would have to list sessions, find the keeper and
  apply the naming rules again on another thread, and could disagree with what the table shows.
- **The app writing the labels into the file.** A second writer on the drawing thread would
  have to take the lock, which may be held for a whole pass.
- **Saving the labels on every pass.** One live session would rewrite the whole file every few
  seconds for nothing.

## Consequences

The saved name is the one the table showed while the session was live, cut to the display
width; a session never seen live by a running ccworld keeps only its folder. Names of
sessions that ended before this change are not recovered. If the history ever gains fields
that only the app knows, they should travel the same way rather than through a new writer.
