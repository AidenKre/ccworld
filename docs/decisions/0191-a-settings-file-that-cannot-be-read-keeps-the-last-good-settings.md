# 0191. A settings file that cannot be read keeps the last good settings in force

Date: 2026-12-24
Status: accepted

## Context
`settings.json` is edited by hand while ccworld runs, and is read again within five seconds.
A half-saved or mistyped file gave every default at once: notifications turned back on, the
snow changed, a keeper session of the person's own became a ship, and Enter on the lighthouse
could start ccworld's own keeper, with its own safety setting.

## Decision
While the file cannot be read, what was last read from it stays in force, the top bar says
so, the keeper is not opened and nothing is written to the file. A file never read since the
start gives the defaults, with the notice. A deleted file is not a broken one: it gives the
defaults and no notice, as before.

## Alternatives
Defaults with a notice still changes what ccworld does behind a typing mistake. Keeping a copy
of the last good file on disk would cover a restart, at the price of a second file that can
differ from the one the person edits. Saving over the broken file from the settings screen
loses whatever the person was writing.

## Consequences
A choice made on the settings screen meanwhile holds for this run, until the file reads again,
and a flash says it was not saved. A file that was broken when ccworld started has no last
good content. `ccworld status` and the usage summary are processes of their own and read the
defaults.
