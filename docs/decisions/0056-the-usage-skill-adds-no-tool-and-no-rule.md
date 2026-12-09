# 0056. The usage skill adds no tool and no rule to the safe keeper

Date: 2026-12-09
Status: accepted

## Context

The summary the keeper's hook writes (0050) is only useful if the keeper reads it when asked
about tokens or transcript space, and says what Claude Code's `cleanupPeriodDays` means for the
user's old sessions without ever acting on it. A safe keeper has `SendMessage`, `ListAgents`,
`Read` and `Edit`, one rule that asks about every send and one that allows editing its notes
(0030, 0034). `Read` has no rule, and `usage.md` lies in the directory the keeper is started in.

## Decision

The built-in profile ships a fourth file, the skill `usage` (`.claude/skills/usage/SKILL.md`),
and a safe launch hands it over with the other two (0035). Nothing else about the launch
changes: not the tools, not the permission rules, not the permission mode.

- **Reading.** The skill tells the keeper to read `usage.md` in its working directory, to say
  first when the totals are incomplete, to answer from the file alone, and with no data to say
  so and not invent a number.
- **The setting.** The skill says Claude Code deletes transcripts older than `cleanupPeriodDays`
  (30 when unset) at startup, that those sessions then cannot be resumed, and that ccworld's totals
  are kept. It forbids suggesting 0, and forbids deleting or editing a transcript or the setting.
  It tells the user to change the number themselves in the settings file of their Claude Code
  configuration directory.
- **Existing keepers.** `install` writes only files that are missing, so a keeper made before
  gets the skill and nothing else is touched. A `CLAUDE.md` of theirs is not rewritten; the
  hook's sentence (0050) names `usage.md` for them. Only new keepers' `CLAUDE.md` says the keeper
  may read it.
- **Size.** Instructions and the three skills are about 6.5 KiB of the 48 KiB allowed, and a test
  keeps them under a quarter of it so the user's own `--append-system-prompt` still fits.

## Alternatives

- **A rule that allows `Read(usage.md)`.** Not needed if Claude Code reads files in the working
  directory without asking, and it would be a change to what a safe keeper may do. If the live
  check finds the keeper is asked, this skill cannot be shipped as it is and the owner decides.
- **Putting the explanation in `CLAUDE.md`.** It is never rewritten for an existing keeper.
- **A command that frees space.** Deleting transcripts is the user's act (#205 out of scope).

## Consequences

- Whether a safe keeper reads `usage.md` without a permission prompt has not been checked live.
  The tests show that no rule stands in the way and that the file is in the keeper's directory,
  not what Claude Code does with a `Read` there.
- A safe keeper whose skills are long gets less room for the user's own additions; the test
  above is the bound.
