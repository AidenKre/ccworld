# 0006. Hook events are appended to one file per session

Date: 2026-12-03
Status: accepted; the pruning rule is superseded by 0024

## Context

Claude Code runs a command hook for each event in each session (`'<exe>' hook`, async, 10 s
timeout). The hook has to hand the event to the ccworld app, which may not be running, may
start later and wants the recent past, or may run twice. Many hooks run at once, from
several sessions and from subagents of one session. Events carry commands and questions, so
they are private. Nothing must grow without bound while ccworld is down for days.

## Decision

**Where.** The state directory is resolved by `paths` from the injected environment, the
same way in the hook and in the app: `$CCWORLD_STATE_DIR`, else `$XDG_STATE_HOME/ccworld`,
else `$HOME/.local/state/ccworld`, on Linux and macOS alike (empty or relative values count
as unset). Events go to
`<state>/events/<session_id>.jsonl`, one file per session. `events` itself takes the
directory as a parameter and never resolves it. The session id names a file, so it must
match `[A-Za-z0-9_-]{1,128}`; anything else is refused before a path is built.

**Privacy.** `<state>/events` must pass `sys::ensure_private_dir`: a real directory (not a
link), ours, mode 0700, not writable by others, with no foreign or open parent. Files are
created 0600. A planted link in a shared directory would otherwise aim the append at
another file; inside a directory only we can write, nobody else can plant one.

**Format v1.** One JSON object per line, keys in this order, a `None` or a zero `bg` left
out: `v` (1), `ts` (ms since the epoch), `event`, `session`, `agent`, `tool`, `tuid` (the
tool call id), `detail`, `note` (a notification's kind, verbatim), `error`, `source`, `bg`
(background tasks), `transcript`. The append order (`seq`) is never written; the reader
assigns it. `agent`, `tool` and `tuid` must be tokens (`[A-Za-z0-9_-]{1,128}`, the shape
of real ids and tool names) and are left out, never cut, when they are not; a `session`
that is not a token is written as `""`. The free text is cut by chars, with `…` last:
`detail` 200, `event`, `note`, `error` and `source` 128. The `transcript` path names a
file, so it is never cut: it is written whole, or left out when it has more than 4096
chars. A line is always under 4 KiB: if it would not be, `detail` is dropped, then
`transcript` (so a path survives only while the whole line fits, a little under 4096
bytes of path, and is dropped, never cut, past that). Without both, the widest line
possible is 3775 bytes (the largest `ts` and `bg`, the two hashes of 0184, 128-byte tokens,
and every free-text char a control char escaped to six bytes), so nothing else is ever
dropped; a test pins that number.

**The append.** The file is opened with `O_APPEND | O_CREAT`, the whole line is built in
memory first and goes out in one `write()`; a short write is an error. With `O_APPEND`
the kernel moves to the end and writes in one step, so lines from concurrent hooks land
whole and in some order, never torn into each other. POSIX promises atomicity only for
pipe writes up to `PIPE_BUF` (512 bytes minimum, 4 KiB on Linux); for regular files a
single small `write` with `O_APPEND` not being interleaved is what Linux and macOS do in
practice, not a documented guarantee (inferred). Keeping lines under 4 KiB keeps us where
that holds best and where a reader tolerating one torn line loses little. A short write
(a full disk) leaves a line without its newline; the next line is glued onto it, and the
reader, which skips a line it cannot parse, loses both events but nothing more.

**Bounds.** A file over 8 MiB is renamed to `<id>.jsonl.1`, replacing an older `.1`, so a
session never holds more than about 16 MiB while ccworld is down. The hook opens the file
first; when it is over the limit, it takes a lock on it (`File::lock`) and renames it only
if the name still points at the inode it holds, then opens a fresh file. Hooks of one
session run in parallel; without this, a hook that saw the full file late would rename the
first hook's fresh file, holding its new line, over `.1`, where the reader never looks for
it. On
`SessionStart` the hook prunes files in `events/` older than 7 days (looking at no more
than 256 entries), so ended sessions do not pile up.

**Versioning.** A reader ignores keys it does not know and treats an optional key of the
wrong type as absent, so new optional keys need no new version. A breaking change (a key
renamed, retyped or given a new meaning) bumps `v`, and readers skip lines whose `v` they
do not know.

## Alternatives

- **A unix socket served by the app.** Events sent while ccworld is not running are lost,
  so the app cannot show what happened before it started, and the hook would need a
  connect timeout on every event. Files survive the app being down and need no server.
- **Claude Code's `http` hook type.** Needs a listening server, loses events while it is
  down, and puts private text on a local port any process can talk to.
- **One shared file for every session.** One hot file for every concurrent hook, no
  per-session rotation or pruning, and a damaged line affects everyone.
- **A database such as SQLite.** A dependency, locking between processes, and far more
  than a line per event needs.

## Consequences

The hook is a few system calls and works whether or not the app runs; the app replays
recent history from the files on start. Disk use is bounded per session by rotation and
over time by pruning. One small window remains: a hook that opened the full file just
before another renamed it writes its line into `.1`, possibly after the reader drained
it. That window is the microseconds between open and write, against a 200 ms poll.
Revisit if lines must grow past 4 KiB, if events
need to reach the app faster than it polls, or if a platform is found where `O_APPEND`
writes of this size interleave.
