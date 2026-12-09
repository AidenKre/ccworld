# 0032. The keeper's hooks are `ccworld keeper-hook` commands that keep no message text

Date: 2026-12-07
Status: accepted

## Context

The keeper's settings have three hook slots (0025, 0030). `ccworld hook` records events for the
sessions ccworld watches and ignores its arguments. The ledger of sends is read by later code,
and a peer message arrives in `UserPromptSubmit` with its whole text.

## Decision

**Commands.** `ccworld keeper-hook approval <directory>`, `status <directory>` (0050) and
`sent`. Each exits 0 whatever it is given and prints at most one line of JSON. `approval`
prints `allow` or nothing, never `deny`. `status` prints `ccworld status --json`'s line as
`additionalContext`, at most 8,999 characters, or says that the status is unavailable.

**Ledger.** `<state>/keeper-sent.jsonl`, mode 0600, one `{"target":"","msg_id":"","time":0}` a
line: `time` in milliseconds, `msg_id` null when the result has none, no line when the result
says the send failed. Past 8 MiB it is renamed to `.1`, as event files are (0006).

**Peer messages.** `ccworld hook` writes a wrapped prompt as an ordinary `UserPromptSubmit`
line with `source` `peer`, the sender's name as `detail` and its mode as `note`. The state rules
read none of the three for that event. No new keys, so format v1 stands (0006).

## Alternatives

- **Words after `ccworld hook`.** A mistyped one would silently record an event instead.
- **New event keys for the sender.** The widest line would pass the bound 0006 pins unless the
  keys were also made droppable.
- **A status without the cut.** Claude Code would cut it where it pleases.

## Consequences

The state directory comes from the keeper's environment, so whoever launches the keeper must
pass on any `CCWORLD_STATE_DIR` or `XDG_STATE_HOME`, or approvals are never honoured. The
place of the id, `tool_response.msg_id`, is not confirmed against a live payload; if it is
elsewhere, every `msg_id` is null. A reader of `source` on a prompt line must treat only `peer`
as meaning another session.
