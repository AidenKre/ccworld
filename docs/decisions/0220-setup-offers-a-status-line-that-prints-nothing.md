# 0220. Setup offers a status line that prints nothing

Date: 2026-12-24
Status: accepted

## Context

Claude Code reports the plan's rate limits to a status line command and to no hook. Without
one ccworld never learns the plan usage, and setup said nothing, so a newcomer had no usage
figures and no sea ice and no way to learn why.

`ccworld statusline` with no command to wrap prints nothing. Claude Code still keeps a row for
it: tried with 2.1.358 in an empty configuration directory, a status line whose command prints
nothing leaves one blank row between the prompt box and the footer. The documentation says the
status line has its own row and that a custom one hides some footer hints.

## Decision

With no `statusLine` in the settings, setup asks before adding ccworld's, and says in the
question that an empty row remains. `--yes` adds none and prints one line that names what is
missing. `--remove` takes it out like every other entry of ccworld's (record 0007). Nothing is
offered while `disableAllHooks` is true, which stops status lines too, or while the hooks
cannot be edited.

## Alternatives

- Add it without asking: it changes how every Claude Code session looks.
- Print the plan usage in it: a second place to design and keep, and it would no longer be
  something a person can accept without looking.
- Only print instructions: the person would have to write the JSON by hand.

## Consequences

Someone who says no is asked again the next time they run setup, which is also the way to add
it later. Revisit if Claude Code gives the rate limits to a hook, or stops keeping a row for an
empty status line.
