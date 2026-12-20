# 0172. Live transcripts are looked at each second, quiet ones of others each hour

Date: 2026-12-20
Status: accepted

## Context

The token worker found a new reply at its next pass over the whole tree, 10 s apart, and
showed it up to 2 s later. That pass also stat-ed every file quiet over 15 minutes once in six
(record 0145): about 1,600 stats a pass at 9,650 transcripts, for files that almost no process
can be writing. Every writer of a transcript on the owner's machine is a Claude Code process
with a pid file, so ccworld knows which sessions can write.

This replaces what record 0145 says of how late a quiet file may be seen.

## Decision

- The app gives the worker the live sessions and their transcripts when they change. Between
  its passes the worker looks every second at each one's own file, its `subagents` folders
  and the agent files new or written within 15 minutes, and reads what changed. Of a folder
  with more than 64 such files it looks at about 64 a second, in turns. A session that
  leaves is looked at for 3 s more, then once at every file it has.
- A pass over the whole tree stats a quiet file of a live session once in six, as before, and
  any other quiet file once an hour by the clock, a 360th of them at each pass.
- A caller that never says which sessions are live (the keeper's hook, the commands) has every
  quiet file looked at once in six, as before.
- The frame thread's subagent scan is unchanged.

## Alternatives

- Stat every file of a live session each second: 1,500 stats a second for one large session.
- The app's OpenTelemetry records: only for sessions started with telemetry, and the same
  reply would then arrive by two roads.
- Follow the folders with change notices: as in record 0145.

## Consequences

- A reply of a live session is shown in about 1 to 3 s. In a folder with more than 64 agent
  files written within 15 minutes it takes up to as many seconds more as there are turns, and
  never longer than the pass over the whole tree, which stats every warm file.
- An agent file of a live session quiet over 15 minutes and then written again is found by the
  pass over the whole tree, as before, and its later replies too until its folder is read again.
- A file quiet over 15 minutes, of no live session, and then written again is counted up to an
  hour later; so is one the worker could not read. A writer with no pid file the host can see,
  such as a container that shares `~/.claude`, is such a case. New files, removed files and
  files written within 15 minutes are found as fast as before.
- The every-second look costs a stat or so a second for each live session and each of its
  agent folders, one for each warm agent file up to about 64 a folder, and reads a
  `subagents` folder again when an agent file is made in it.
- The names of a live session's agent files are held twice.
- While a pass cannot run, because the lock is busy or a save fails, only the whole passes go
  on, at their backed-off spacing.
- A quiet background agent of a session id left by `/clear` or `/resume` may be counted up to
  an hour late.
- A reply copied into a fork before the original is read may be credited to the fork. The
  totals are unchanged.
