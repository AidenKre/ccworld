# 0092. tokens --json says where each session's requests went

Date: 2026-12-10
Status: accepted

## Context

A weekly token report (#289) wants, per session, which helpers (subagents) used the tokens,
how large the context of each request was, and what kind of prompt started the work. The
history file of records 0045 and 0082 keeps four kinds, cold and judged requests, models,
requests and compactions per hour and day. An older ccworld sets a whole file aside when a
tally is not seven numbers or a `detail` entry is not three elements, so neither can grow.

## Decision

Each bucket's `Detail` gains a `Spend` (`tokens::spend`), folded and summed with it. It is
saved in a new member of the session's object, beside `detail` and record 0090's `more`, left out while no bucket of
the session has one:

`"spend":{"hours":{"<UTC hour start s>":S},"days":{"<local day>":S}}`, where
`S = [{"<helper>":["label","model",in,cw,cr,out,requests]}, [u50k,f50k,f100k,o150k,largest],
[[requests,in,cw,cr,out] for user, session, task, other]]`.

A file cursor gains `"started":["<starter>","<starter>"]`, the starter of its own stream and
of its inline sidechain, left out while both are `other`, so a read resumed part way keeps
the prompt it was in.

Printed per session row after `models`:
`"helpers":[{"label","model","input","cache_write","cache_read","output","requests"}]`,
`"context":{"under_50k","from_50k","from_100k","over_150k","largest"}`,
`"started_by":{"user"|"session"|"task"|"other":{"requests","input","cache_write","cache_read","output"}}`.

- **Helpers.** A helper is one `agent-*.jsonl` under the session's `subagents` folder, known
  by the FNV-1a hash of its file name in hex. `label` is `agentType` from the
  `agent-*.meta.json` beside it, `unknown` without one. `model` is the reply's
  `message.model`, else the meta file's `model`, else `unknown`; a helper whose replies name
  two models shows `unknown`. The meta file's `description` is parsed with it but never kept or printed. A
  session keeps at most 100 helpers apart; the replies of any later one are summed under the
  key and label `more`. Helpers are printed largest first, `more` last. Inline sidechain
  replies of older Claude Code have no file of their own and count in no helper.
- **Context.** Each request (not a top-up) is counted by input + cache write + cache read:
  under 50,000; from 50,000 (to 99,999); from 100,000 (to 150,000); over 150,000. `largest`
  is the highest; folding and summing take the larger.
- **Started by.** A `user` line, or an `attachment` line whose `attachment.type` is
  `queued_command`, that carries `origin.kind` (on the line, or for the attachment on the
  attachment) is a prompt. Each request and its four kinds (top-ups add their tokens, not a
  request) go to the latest prompt before it in its stream: `human` is `user`; `peer` is
  `session`, or `task` when the origin has `handback`; `task-notification` is `task`;
  `channel`, `coordinator`, any other kind, and a request with no prompt before it in its
  stream (a helper's own file, as its prompt comes from its session) are `other`.
- **No `schedule`.** Nothing in this repository, its fixtures or the field names the issue
  gives establishes a mark for a prompt started by a schedule, so the key is left out rather
  than guessed at. Such prompts count under whichever kind their origin names.
- **Names.** Labels and models are kept only if 1 to 64 bytes of ASCII letters, digits and
  `._:@/-`, when read and when loaded; any other is `unknown`. A helper key that is not 16
  hex digits or `more` is dropped on load.
- Every spend is counted once, with the reply it belongs to (the ledger of record 0045): a
  reply copied into a fork or resumed session adds nothing again.

## Alternatives

- **More elements in `detail`'s array.** An older ccworld would set the whole file aside.
- **Keying helpers by `agentType`.** One number per kind would hide which run cost most;
  hashing the file name keeps runs apart without saving a path.
- **Guessing `schedule` from a prompt's text.** Text is never kept or matched, and a guess
  would be wrong in both directions.

## Consequences

- An older ccworld reading a new file ignores `spend` and `started`, keeps every tally,
  detail and id, and drops them at its next save. A file of the previous format loads with
  every total unchanged and is saved byte for byte as it was until something is spent.
- Nothing before this change is known: hours counted before it have no spend, so their
  `helpers` are missing, their `context` counts are 0 and their tokens are under no
  `started_by` kind. A window reaching back before the upgrade undercounts all three, while
  the row's totals and models still include those hours. Transcripts are not read again.
- Size: measured by encoding a hand-made history of 800 sessions with 20 hourly buckets
  each, each bucket with two helpers, two starters and context counts: 1.90 MB became
  6.51 MB, about 288 bytes per bucket. The same without helpers is 119 bytes per bucket. The ids, which
  are most of a large file (record 0045), are unchanged, so a 64 MiB cap that held a file
  before is reached only by histories several times larger in buckets; the cap is unchanged.
