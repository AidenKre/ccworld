# 0035. A safe keeper is given its instructions as appended system prompt

Date: 2026-12-07
Status: accepted

## Context

A safe keeper starts with `--setting-sources ""` (0026), so Claude Code cannot be relied on to
load its directory's `CLAUDE.md` or skills (0034). That `CLAUDE.md` is the written defence
against instructions hidden in other sessions' text (0025). `--append-system-prompt` was seen
to work under empty setting sources.

## Decision

With safety on, the launcher reads `CLAUDE.md` in the profile's directory, and for the built-in
profile also the `brief` and `relay` skill files, and passes the text as one
`--append-system-prompt=`. The user's own `--append-system-prompt` values are joined after it,
because of two flags only one would count. A missing file is left out; the launch is refused if
the built-in `CLAUDE.md` is missing, or a file is there and cannot be read or is over 32 KiB.
No tool and no settings source is added. Safety off is unchanged.

## Alternatives

- **The `project` setting source.** It would also load that directory's permissions and hooks.
- **`--add-dir` or a `Skill` tool.** Each widens what a safe keeper can do.
- **The built-in text from the binary.** The user's edits would be ignored.

## Consequences

The instructions are fixed at launch and visible in the process's arguments. The skills are
text in the prompt, not skills the keeper can invoke. A directory of the user's own gives only
its `CLAUDE.md`, and files it imports are not followed.
