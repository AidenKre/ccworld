# 0188. The logbook is a file of state changes, written by the one ccworld that holds its lock

Date: 2026-12-23
Status: accepted

## Context
A later panel has to say what happened while the person was away, and only the present state of
each session is held, in memory. Several ccworld windows may be open, none may sync to disk on
the main loop, and the state directory is private but its files still must hold no text of a
session.

## Decision
`<state>/logbook.jsonl`, mode 0600, one JSON object a line: `{"t":<ms>,"k":"<kind>"}`, with
`"id"` for a session and `"until"` (the reset time in seconds, to tell one limit from the next)
for a plan limit. The kinds are `arrived`, `working`, `blocked`, `finished`, `idle`, `limited`,
`failed`, `left`, `plan-limit`, `opened`, `closed` and `open`, the sign left every five minutes.
A session first seen logs `arrived`, then its state unless that is idle. A line with no newline
or that does not read so is skipped. The lines are read by their fixed shape, not by a JSON
reader, which only the modules that read other programs' files and the settings use. An id is written only if it has the form of a session id.

The writer is whoever holds `File::try_lock` on `<state>/logbook.lock`, a file of its own since
trimming replaces the logbook. Another ccworld tries again every 30 s and, when it gets the
lock, reads the last states back and goes on. It logs no `opened`: it was open all along.

The writer appends from the main loop with no sync; a tick with nothing new makes no call. The
copy trimmed at opening, before anything is drawn, is synced; a copy trimmed for size while
running is not. Entries older than 30 days go at opening; past 1,000,000 bytes the oldest go
until 750,000 are left.

The first comparison waits a second after opening: the first poll does not read the events of a
session that has been quiet. A `finished` that would follow `idle` with an earlier time is not
logged, since whether a turn was looked at is not on disk.

## Alternatives
- **A thread of its own.** It could sync every trim, for a channel, a join at exit and a second
  copy of the states. An append of a few lines to a local file does not wait for the disk.
- **The token worker.** It exists to read transcripts, and `tokens` would have to know the fleet.
- **Every ccworld writing, under the lock.** Each change would need the file read back to see
  whether another had logged it, and two views differ for a poll.

## Consequences
A power cut soon after a trim made while running can leave the file empty. A state shorter than
a tick, or changed and changed back while no ccworld writes, is not seen. A session idle for so
long that its lines were trimmed for size arrives again after a restart. The spans ccworld was
closed come from the lines themselves: from the last sign of life before each `opened`.
