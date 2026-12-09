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
ccworld never writes `command` to. A program that is not found, or a directory that does not
exist, is a plain refusal with nothing run.

## Alternatives

- **Run it through a shell.** Expansion would make a value in the file mean more than it says.
- **Open the tab for it.** The command does that; ccworld would have to know its program.

## Consequences

A press before the command's keeper has written its session file runs the command again: ccworld
keeps no record to tell. Whoever can write the settings file can run a program as the owner, as
they could from a shell start file. `dir` must exist: nothing makes it.
