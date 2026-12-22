# 0173. The history is saved at most every 120 s once it is read

Date: 2026-12-20
Status: accepted; supersedes the save every 30 s after the first reading of 0045

## Context

The worker rewrote the whole history file every 30 s while any session was working. On the
file of a 12,000-session history that save is 957 M instructions (687 M to encode, 270 M for
the write and its sync), and with two sessions working it was the largest single cost of a
busy ccworld: skipping it took 11.4 M E-cycles/s off a 60 M reading at 680x200 (ledger
entry of 2026-12-20).

What a process that dies between two saves loses. The file holds the totals, the reply ids and
the place each transcript was read to, all saved together under the lock. The next start loads
them and reads each transcript on from its saved place, so every reply written since the last
save is counted again, from the transcripts, and none twice (the ids are saved with the
places). What a restart cannot get back:

- the label (name, folder, keeper mark) of a session that began and ended between the last
  save and the death: labels come from the live sessions, which are told to the worker again
  at start;
- the replies of a transcript Claude Code deleted in that time, which it does only for files
  older than `cleanupPeriodDays`.

A clean exit (end of the loop, SIGTERM, SIGHUP, SIGQUIT) saves what was held back
(`Collector::flush`, after the worker's stop). It skips that save when the lock is busy or
another writer saved since. The keeper's hook and the commands save at once
(`save_every_ms` 0) and the worker adopts their file, so their numbers are not made older.

Adopting another writer's file (`Collector::replace`) drops what the worker had not saved.
The replies are read again. The labels of sessions that already ended are not.

## Decision

`Timing::DEFAULT.save_live` is 120 s. The 5 s spacing while the first reading goes on and the
save at its end are unchanged. No save is added at SessionEnd: the worker is told nothing of
it, a session that ended is held in memory until the next save or the exit, and a save for
each session end would be a full rewrite for a label.

## Alternatives

- 300 s (the most allowed): leaves a window of 5 minutes for the label loss and for
  `ccworld tokens` to be behind, and saves only 60 % of what 120 s leaves.
- 60 s: halves the cost only.
- Saving only the part that changed: the encode is the cost, and a file with one changed
  session is still written whole; this is a later change of its own.

## Consequences

- A killed ccworld (SIGKILL, a panic, a power cut), or one whose save at exit is skipped, can
  lose the labels of sessions that began and ended within the last 120 s. Its totals are read
  again at the next start, from places up to 120 s old, which is a few hundred KB of
  transcript.
- A running ccworld that adopts another writer's file can lose the same labels, over the same
  window of up to 120 s.
- `ccworld tokens` reads the saved file and says how old it is: while ccworld runs it can be
  up to 120 s behind, not 30 s.
- The keeper's hook, when it loads the file, has up to 120 s of transcript to read within its
  one-second budget instead of 30 s; one it cannot finish reports the totals as behind.
- A reason to revisit: a loss that shows up in labels, or `ccworld tokens` needed fresher.
