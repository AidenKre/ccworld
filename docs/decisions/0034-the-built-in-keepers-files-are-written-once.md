# 0034. The built-in keeper's files live in ccworld's configuration directory, written once

Date: 2026-12-07
Status: accepted

## Context

The built-in keeper's behaviour is text: instructions, a notes file and two skills. The user is
meant to edit them. A safe keeper gets `Read` and `Edit` only for a notes file (0026), and the
rule that allows editing it is refused for a path under `.claude` (`settings_gen`). Claude Code
documents that without the `project` setting source it loads neither a directory's `CLAUDE.md`
nor its skills, and that a `--tools` list has to name `Skill` for skills to be used.

## Decision

The built-in profile's directory is `keeper` in ccworld's configuration directory, and its notes
file is `notes.md` there. ccworld carries `CLAUDE.md`, `notes.md` and the `brief` and `relay`
skills inside the binary and, when it starts with the keeper in that directory, writes each one
that has nothing at its path. What is there is never replaced or read, and a link where one of
the directories below the keeper's belongs stops the writing. A `dir` in the settings that names
this directory keeps the notes file, which 0031 drops for any other. The instructions import no
file, so text the model wrote never becomes part of them (it is told to read the notes).

The settings screen lays the settings file over this profile, so it shows what is launched.

## Alternatives

- **The state directory.** These are files a person edits, which is what configuration is.
- **Rewrite at every start.** It would undo the user's edits.
- **Replace a file the user never changed when ccworld ships a new one.** It needs a record of
  what was shipped; nothing asks for it yet.

## Consequences

A deleted file comes back at the next start; an emptied one stays empty. A newer ccworld does
not update files already there. A configuration directory under a git repository or `.claude`,
or with a pattern character in its path, is not suited: the notes rule is then refused or the
saved approval is written at the repository's root (0025).

With safety on, as 0025 and 0026 launch it, the keeper does not load these instructions or
skills. They apply with safety off, or once the safe launch is changed to load them: that is a
decision about what safety covers and needs a record of its own.
