# 0024. The hook's prune rotates through the directory and spares live sessions

Date: 2026-12-07
Status: accepted

## Context

ADR 0006 has the hook, on a `startup` `SessionStart`, delete event and snapshot files older
than 7 days, looking at no more than 256 directory entries. Two faults followed from that
wording (spec-decisions g-d-longrun-2 and g-d-longrun-3, and spec R2 as amended):

- The 256 entries were always the first 256 of the listing, and no cursor was kept. While
  those were young or the starting session's own, every file behind them stayed for ever.
- A session still running, for example one blocked over a holiday, had its events deleted
  after 7 days, so its ship would come back in the wrong state.

## Decision

`prune_dir` lists every name (no stat), sorts the names that may be pruned, and stats or
deletes at most 256 of them, starting at the caller's offset modulo their count and
wrapping. The hook and the app pass the clock in milliseconds as the offset, so repeated
prunes reach every file without any state on disk.

Before pruning, the hook reads `<claude>/sessions/*.json` (`claude::sessions::session_ids`,
file existence only, no pid check). The hook keeps the files of the sessions named there up
to 30 days, then deletes them all the same, so a crashed session whose file lingers cannot
keep them for ever. That bound is what an event file gets. A snapshot usually goes sooner:
every status line write deletes snapshots older than 24 hours and keeps at most 256, so for
`statusline/` the 30 days matter only while no status line runs. If that directory cannot
be read the hook deletes nothing. `HookDirs` carries the directory, resolved in
`commands.rs` from the environment `main.rs` gathered. The app's own prune (24 hours, once
a minute) likewise deletes nothing while that directory cannot be read, and, as the hook
does, skips an events or statusline directory that fails `ensure_private_dir`.

## Alternatives

- **A cursor file.** A new format, and two hooks starting at once would race on it.
- **No cap, or a larger one.** The cap bounds the stat and unlink calls a hook spends on the
  path of a session start.
- **The app refreshing the files of live sessions.** Does nothing while ccworld is not
  running, which is exactly the holiday case.

## Consequences

A directory of more than 256 old files is emptied over several session starts, not one.
The hook now reads Claude Code's session files on a `startup`, at most 64 KiB each. Revisit
if Claude Code stops writing `<claude>/sessions` or session files stop naming `sessionId`.
