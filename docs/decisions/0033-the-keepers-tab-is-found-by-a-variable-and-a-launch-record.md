# 0032. The keeper's tab is found by a window variable and a record of what was launched

Date: 2026-12-07
Status: accepted

## Context

Pressing the key twice must not start two keepers, and a leftover window must not count as a
live one (0025). A window's title is set by the program in it. Claude Code's session file
appears some time after the program starts and takes a new session id on `/clear`, so it does
not say reliably whether a tab is the keeper's. The built-in profile's directory was open
(0031).

## Decision

The window carries the user variable `ccworld_keeper`, holding the session id the launch
passed as `--session-id`, a new one each time. `ccworld_keeper.tab` in the state directory
holds three lines: that id, the pid of the process the terminal started, and its start time.
An exclusive lock on the file is held from the check to the launch.

A tab is live when its variable holds the recorded id, its process is the recorded one and
that process still runs. A live tab is focused. With none, a recorded process that still runs
elsewhere stops the launch; otherwise every window carrying the variable is closed and a new
tab is opened. Only the kitty ccworld runs in is asked.

The built-in profile's directory is `keeper` in ccworld's configuration directory, made on the
first launch. A directory the user named is never made.

## Alternatives

- **The title.** The program in the tab changes it.
- **Claude Code's session file alone.** A second press during start-up, or one after `/clear`,
  would close a working keeper.
- **The process's arguments.** A program may rewrite what the system shows of them.
- **Trying the lock and giving up.** The second press would report nothing useful; waiting, it
  focuses the tab the first one opened.

## Consequences

The record needs no reading of Claude Code's files and works through a restart of ccworld. If
it is lost while a keeper runs, the next press closes that keeper's window and opens another.
Two ccworlds with different state directories do the same to each other. Another terminal
needs its own way to mark a tab.
