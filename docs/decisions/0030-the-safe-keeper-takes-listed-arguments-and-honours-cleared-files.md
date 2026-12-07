# 0030. A safe keeper takes only listed arguments, and honours only rule files this run cleared

Date: 2026-12-07
Status: accepted

## Context

0026 refused a list of extra arguments that would undo safety. Claude Code has flags its help
does not show, `--managed-settings` and `--plugin-dir-no-mcp` among them, so a list of what to
refuse cannot be complete. And a saved rule judged by the age of its file (older than the run
record means stale) passes as new when anything else writes the file, which can happen to a
file whose cleanup failed.

## Decision

**Arguments.** This replaces the refused list of 0026; the rest of 0026 stands. With safety
on, the extra arguments may only be `--effort`, `--append-system-prompt`, `--system-prompt`,
`--fallback-model`, `--verbose` and `--debug`, a value following as the next argument or as
`=value`. Everything else is refused, positional arguments and `--` among them, as is a name
or model that starts with `-`. A following argument that starts with `-` is never read as a
value. Safety off is unchanged.

**Rule files.** The run record (0028) lists the files from which this run has removed the
`SendMessage` allow or found it absent. A file not listed loses the allow whatever its age,
and is listed only if that succeeded; a listed file is left alone. The approval hook says yes
only if the record is live, the file is listed, it holds the allow and it was modified after
the record was written.

## Alternatives

- **A longer refused list.** Open to every flag Claude Code adds or hides.
- **The file's age alone.** A rule that survived a failed cleanup becomes honoured as soon as
  the file is written again.

## Consequences

A harmless flag is refused until it is added to the list; a user who needs it can turn safety
off. A cleanup that fails costs prompts, not approvals. Two windows adding to the record at
once can lose an entry, which only means that file is cleared again.
