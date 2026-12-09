# 0061. A keeper command is run as written, and nothing else is done

Date: 2026-12-09
Status: accepted

## Context

An owner who starts the keeper with their own script (0060) needs the keeper key to run that
script, and needs ccworld to leave the agent's directory and settings as the script set them. A
launch of ccworld's own always adds a `--settings` file, hooks, `--session-id` and instructions,
and edits `.claude/settings.local.json` of the directory.

## Decision

A keeper profile may set `command`, a list of strings whose first is the program. With no live
keeper (0060) the keeper key runs it once: the program is found by `find_program` on the `PATH`
of ccworld's environment, its arguments are passed as they are with no shell, no `~` and no
`$VAR` expansion, and it starts in the profile's directory with ccworld's environment, no
standard input, its output discarded and a process group of its own (`sys::spawn_detached`).
ccworld does not wait for it. Nothing else is started, read or written: no settings file, hooks,
`--session-id`, instructions, state directory or record, and the rule file is not opened at the
key, at start (the built-in files are not written either) or at quit (`quit` is given the rule
file of a directory whose profile now has a command, which it spares). `safety`, `model`, `name`
and `args` are ignored.

The command comes only from the settings file in the owner's configuration directory, which
ccworld never writes `command` to. An absolute program is used as it is, with or without a `PATH`;
any other name is looked up on `PATH`. A program that is not found, or a directory that does not
exist, is a plain refusal with nothing run. The directory is the profile's `dir`, and it must be one of the owner's: ccworld's built-in
keeper directory, which is the profile's whenever `dir` is not set (and is left in place once the
built-in keeper has run), is refused whether or not it exists, with "the keeper's directory is
ccworld's own: set "dir" in the settings". The check canonicalizes both the profile's directory
and ccworld's keeper directory before comparing, so the refusal holds under any spelling of that
directory that resolves to it on disk, including a `..` path or a symlink. A command never creates a directory.

A `command` key that cannot be used (not a list, not strings, empty, or an empty program) is
never dropped: the press refuses with `keeper command in settings is invalid: <why>` and starts,
writes and edits nothing, so that it can never turn into ccworld's own launch. Only a profile
with no `command` key at all launches as before.

After a start the key refuses a further start for 10 seconds (`COMMAND_WINDOW_MS`), with a
message that says how long is left, so a held key or a quick second press starts one process.
Ten seconds is long enough for a command to open its tab and write its session file, and short
enough to try again soon after one that failed. The window is not ended by the process exiting:
ccworld does not wait for it. It is kept in the running ccworld, not in a file.

## Alternatives

- **Run it through a shell.** Expansion would make a value in the file mean more than it says.
- **Open the tab for it.** The command does that; ccworld would have to know its program.

## Consequences

A press after the window but before the command's keeper has written its session file runs the
command again: ccworld keeps no record to tell. At quit, a rule file is spared by its path or as
the same file by another spelling (`canonicalize`). Whoever can write the settings file can run a program as the owner, as
they could from a shell start file. `dir` must exist: nothing makes it. A damaged settings file, which says nothing of a `command`,
is as it always was: the built-in profile.
