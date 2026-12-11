# 0101. `% of usage` counts subagents, and is taken from the token history

Date: 2026-12-10
Status: accepted

## Context

`% of usage` counted only each session's own replies, so a session whose agents did the work
showed a small share. Record 0042 kept it so because the owner had asked for that; the owner
has since asked why sessions do not show their subagents' token usage. The token table (`u`)
already counts subagents in its share. Record 0045's history holds each session's output per
hour, its subagents' included, and is saved, so it survives a restart.

## Decision

This replaces what record 0042 says about `% of usage`. A running session's share is its output
over the running sessions' output in the token history, from the start of the hour that was
current five hours ago. Until the history has read every transcript once and its reader has
caught up since this start (a saved history lacks what was written while ccworld was not
running), and where there is no history, the share is the sessions' own replies over the last
five hours, as before.

## Alternatives

- **The followed subagent files.** After a restart they say nothing about the last five hours.
- **Reading every subagent file of the window at start-up.** A second reading of what the
  history already holds, and one session can leave thousands of files.
- **Own replies from the transcript plus the subagents' part from the history.** Two parts of
  one number over different spans.

## Consequences

The share and the token table's 5h row count the same tokens, though the table's share is of
all sessions, ended ones included. The span is whole hours, so five to six of them. A share
follows new output by up to about 12 s (the history's reader looks every 10 s when idle).
