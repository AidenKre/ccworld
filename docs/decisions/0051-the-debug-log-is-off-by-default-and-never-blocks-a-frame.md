# 0051. The debug log is off by default, written by its own thread, and holds names and numbers only

Date: 2026-12-09
Status: accepted

## Context
When ccworld misbehaves on someone's machine nothing remains to look at afterwards. A log
could fix that, but ccworld paints five frames a second in a terminal where one stalled frame
is visible, runs all day, and handles other people's prompts and transcripts. The repository is
public and the owner shares logs to get help, so what is written matters as much as how.

## Decision
- The log is off unless `--debug` (default run and `run`) or `CCWORLD_DEBUG=1|trace` asks. Only
  `run_fleet` reads them: the hook, the status line and the keeper's hooks never start a log,
  whatever the environment says.
- Events go through a bounded queue (4096 lines) to one writer thread. A full queue drops the
  line and counts it; the count is written as a `debug` / `dropped` line at the end. The frame
  loop never waits on the disk. The file is flushed after half a second of quiet, at the end,
  and in the panic hook.
- Lines are JSON objects, one per line, written by a small encoder in `debug/line.rs` (reading
  them back for `debug tail` uses the JSON object parser ccworld already has): `t_ms`, `level`, `area`, `event`, `fields`. Levels are error, warn, info,
  debug, trace; `--debug` and `CCWORLD_DEBUG=1` write up to info, `trace` writes all.
- Files are `<state_dir>/debug/ccworld-<start unix s, 10 digits>-<number, 6 digits>.jsonl`,
  mode 0600 in a private directory. A file never passes 8 MiB; the next line starts a new one.
  The newest 5 files are kept, earlier runs' included, so the log is at most 40 MiB.
- What may be written is decided where events are made, by `debug::redact`: session ids cut to
  8 characters, paths with `~` for home, files as 8 hex digits of a hash, typed or generated text
  as its length. As a second line of defence every string written has the home directory
  replaced by `~` and is cut at 4096 characters, and a line over 16 KiB loses its fields.
- The writer counts its own busy nanoseconds (`Logger::busy_ns`), so the profiler can take the
  log's cost out of what it reports instead of blaming ccworld for it.
- `debug::enabled(level)` is one atomic read, so callers ask it before building fields and an
  off log costs no allocation, no lock and no thread.

## Alternatives
- The `log` or `tracing` crates: a new dependency for a small writer, and no way to make the
  redaction rule part of the API.
- Writing on the calling thread with a flush per line: the disk can stall a frame.
- Using `ccworld_json` to write the lines: it is limited to the files that parse Claude's and
  ccworld's own files, and widening that list is a change to the quality bar's configuration.
- One growing file: no bound on disk use, and a long-running ccworld would fill it.
- Logging everything and filtering when reading: the private data would already be on disk.

## Consequences
- A burst larger than the queue loses lines, and says how many.
- A panic hook is installed after the one `ccworld_term::open` installs, so a panic is written
  first, then handed to that hook, which puts the screen back. The panic line's message is cut
  to 200 characters: a standard-library message can quote text the program was handling.
- The last event of a run (`quit`) and the dropped count wait up to half a second for room in
  a full queue instead of being dropped. If the writer cannot be told to stop in that time,
  shutdown gives up on it and does not join its thread: every sender to the queue is alive
  until the process ends, so the writer would never see the queue disconnect.
- `debug tail` shows every control character except the tab as `?`, in our lines and in any
  other line in the files, so a log can never drive the terminal it is printed on. Only
  regular files named like ours are read, counted or pruned.
- Every later event is a call site that must pass names and numbers; reviewing a new event
  means checking its fields against `debug::redact`, and each area has a privacy test.
- Revisit if lines are lost in normal use, or if a field is needed that cannot be shortened.
