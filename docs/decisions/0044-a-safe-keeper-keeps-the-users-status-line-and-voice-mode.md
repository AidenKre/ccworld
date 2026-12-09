# 0044. A safe keeper keeps the user's status line and voice mode, and no other setting

Date: 2026-12-08
Status: accepted

## Context

A safe keeper is started with `--setting-sources ""` (0030), so the user's Claude Code settings
are not loaded. `statusLine`, `voice` and `voiceEnabled` are set only there and `/voice` writes
there: the keeper had no status line, and voice mode could not be used in it. On Claude Code
2.1.340 a `statusLine` in the `--settings` file ran and was drawn. That voice settings are read
from `--settings` too was taken from the program's strings; recording was not tried.

## Decision

With safety on, those three keys are copied, where present, from `settings.json` in Claude
Code's configuration directory into the `--settings` JSON, when the keeper is started. Nothing
else is copied. A value without the expected shape is left out: Claude Code can skip a whole
settings file over one bad value, and the ask rule and hooks are in the same file.

## Alternatives

- **`--setting-sources user`.** It also loads the user's hooks, permissions and `env`, which
  are what safety keeps out.
- **Copying every setting that looks harmless.** The list would have to follow Claude Code,
  and one wrong entry could loosen the keeper.
- **Copying the three values unchecked.** One bad value could cost the ask rule.

## Consequences

The values are those of the keeper's start. `/voice` inside the keeper reports the setting as
fixed at startup; turn it on in another session and start the keeper again. The status line is
the user's own command, run in the keeper; if ccworld setup wrapped it, ccworld now records the
keeper's plan usage like any session's. A user file that is missing, damaged or over 1 MiB
gives a keeper without the three. The copy travels in the settings file, not in the launch, so
it does not count against kitty's 60 KiB.

The shape check was written without Claude Code's schema: only the voice modes `hold` and `tap`
were found in the program's strings. If it is stricter than Claude Code, a value is dropped
without a word, so look here first if one of the three is missing. A field it does not name is
passed on unchecked.
