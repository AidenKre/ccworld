# 0060. A keeper started outside ccworld is named by a session file

Date: 2026-12-09
Status: accepted

## Context

ccworld knows a keeper only by its own launch (0043): the process of the tab it opened, from
the launch record. An owner who starts the keeper from their own script, with their own flags,
settings and restarts, has a keeper that ccworld does not know. It draws that session as a
ship, and the keeper key starts a second keeper next to it.

## Decision

The keeper profile may name a `session_file`, an absolute path. Its first line is a Claude Code
session id that the owner's script writes. While a live session has that id, it is the keeper:
the same `FleetView::keeper` the launched one is, so the lighthouse shows it and the ordinary
list does not. A live adopted keeper takes the place before the launch record's.

Alive is decided as for every session: the session file's pid, through `procs::probe_starts`
and `procs::alive`, so a reused pid does not count. The file is read again at each keeper
key press and at each refresh of the session directory, and nothing is cached across them. A
missing, blank, unreadable or unfit file, or an id that is not alive, is no adopted keeper and
no error.

The keeper key for an adopted keeper only focuses the window that carries the user variable
`ccworld_keeper`, whoever started it (`ccworld_term::focus_marked`), and writes no launch record
and takes no lock. With no such window it says that the keeper runs outside ccworld, and starts
nothing. `ccworld status --json` lists the adopted session with `"keeper": true`; for every
other session the member is absent. A keeper that ccworld launched stays out of that list.

`session_file` is read from the settings file and never written back by ccworld: only the owner
sets it. ccworld does not write the session file, read the session's transcript or add a hook.

## Alternatives

- **Match the session by name or folder.** A session of the owner's named like the keeper would
  lose its ship (0043 rejected this too).
- **Record the pid in a ccworld-owned file.** The owner's script would have to run a ccworld
  command at each restart; a file it writes itself is one line of shell.
- **Read the process's arguments for the session id.** One more `ps` per session on every probe.

## Consequences

An adopted keeper depends on the owner's script keeping the file and the tab's user variable
right. After `/clear` inside the keeper the id changes, and until the script writes the new one
the session is a ship again. The file is read once a second, as the session directory is.
