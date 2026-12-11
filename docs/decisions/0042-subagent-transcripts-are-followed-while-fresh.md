# 0042. Subagent transcripts are followed only while fresh, and only for the rate

Date: 2026-12-08
Status: superseded by 0100

## Context

A session's rate left out what its subagents write. Claude Code puts each subagent's replies,
marked `isSidechain`, in `<transcript without .jsonl>/subagents/agent-*.jsonl`; a workflow's
are in `subagents/workflows/<run>/`. None of this is documented by Claude Code. The folder is
never emptied and one session can leave thousands of files. Listing a folder of 3,000 files
and statting each took about 4 ms on a Mac (a script, not ccworld's own look).

## Decision

`claude/transcript/subagents.rs` looks through the folder every 5 s, two levels deep and
through no symbolic link, and follows at most 32 `agent-*.jsonl` files written in the last
60 s, the latest first, with the same tail as the session's own transcript. From them it
takes only each reply's id, time and output tokens, into samples that only the rate counts.
A reply's id is remembered for 10 minutes, so it counts once.

## Alternatives

- **Following every file.** Thousands of readers and a look at each every second.
- **The newest folder or file only.** Parallel agents write at the same time.
- **Letting the session's reader accept `isSidechain` lines.** A subagent's model, context and
  errors would replace the session's.
- **Adding the samples to the session's own.** `% of usage` would change with them, which the
  owner asked it not to.

## Consequences

A new subagent file is noticed up to 5 s late; its output is then read from the file, so it
is not lost. With more than 32 subagents writing at once the rate is low. If Claude Code
moves these files, the rate quietly returns to the session's own output.
