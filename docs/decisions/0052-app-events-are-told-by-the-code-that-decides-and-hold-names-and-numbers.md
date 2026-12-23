# 0052. App events are written by the code that decides, and hold names and numbers only

Date: 2026-12-09
Status: accepted

## Context
Decision 0051 made the debug log. Filling it means a call in many places: input, polling, the
frame, layout, the cache clock, the keeper, the transcript and event readers. The repository
is public and the owner shares logs, so each call is a place where a person's text could leak,
and the frame loop must not pay for any of them while the log is off.

## Decision
- Each event is written by the module that makes the decision, through `debug::log` with a
  closure, so nothing is built while the level is not wanted. `model/` never calls the log: the
  caller compares what the model reports before and after (`app::run::trace` does this for
  sessions) and writes the difference.
- A key is written by name and by the mode it hits (`fleet`, `rename`, `settings`, `usage`, `small`).
  A character is named only when it is a command letter and the rename editor is not open;
  anything else, and everything typed in the editor, is `char`. A paste and a rename are
  written as `<N chars>`. Typed text is never a field.
- Session changes carry the 8-character id and a reason taken from what the poll found (a hook
  event name, `found`, `restarted`, `session_end`, `process_gone`, `file_gone`), never the
  session's name, folder, working directory or any text of an event.
- One exception to "session changes never carry the folder": the `keeper open` event writes the
  final component of the keeper's folder, never the path. It is the keeper's own folder, named
  in ccworld's settings, not a session found by the poll, and the name tells which attempt a
  line belongs to when a profile points the keeper at another folder.
- A reason from the outside world (the terminal's refusal, an I/O error) is written by its
  kind (`PermissionDenied`, `failed`), never by its words, which can quote paths and text.
- A file a reader cannot use is written as the 8 hex digits of a hash of its path, the line's
  place and a kind. A line's place counts the lines the reader has handed out since it began on
  the current file; a reader that began mid-file (the replay window) counts from there, so it
  is a place in what ccworld read, not always a line number of the file. A file that stays
  unreadable is written once, and again only if the kind changes or after a good read.
- The hook never has a log (0051), so a failure in the hook cannot be written by it. Hook and
  event-file problems are written where the fleet process sees them: the event reader, for a
  file it cannot read, a line it cannot decode and a line naming another session.
- Frame timing reads the clock only when the log wants debug events; an overrun is a tick over
  10 ms, written with the time of its poll, notice, compose and present phases.
- Debug-level events appear only under `CCWORLD_DEBUG=trace`, because `--debug` writes up to
  info (0051).

## Alternatives
- Calling the log from `model/`: it would no longer be pure, and its tests would depend on a
  process-wide log.
- Writing typed characters, or the key's text, to make a log easier to read: the log would be
  a key logger for the rename editor.
- Writing error messages: they quote paths and sometimes the text being handled.
- Starting a log in the hook so its errors could be written: the hook runs inside Claude Code's
  process on every event and must stay free of any file it does not need.

## Consequences
- Every new event is a call site that must pass names and numbers; its test reads the file
  back and checks that a fake home, a fake prompt and a fake typed name are absent.
- Unit tests share the process-wide log, so they take turns (`debug::capture`) and find their
  lines by a value only they use.
- Revisit if an event is needed whose field cannot be shortened, or if hook failures need to
  be seen when ccworld is not running.
