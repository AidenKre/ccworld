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
[[requests,in,cw,cr,out] for user, session, task, other], {"<tool>":[calls,result_tokens,
large_results]}, repeat_reads]`, and `"reads":["<hash>"]` beside `hours` and `days` holds the
hashes of the files the session's `Read` calls read. A loader takes `S` with or without its
last two elements.

A file cursor gains `"started":["<starter>","<starter>"]`, the starter of its own stream and
of its inline sidechain, left out while both are `other`, so a read resumed part way keeps
the prompt it was in.

Printed per session row after `models`:
`"helpers":[{"label","model","input","cache_write","cache_read","output","requests"}]`,
`"context":{"under_50k","from_50k","from_100k","over_150k","largest"}`,
`"started_by":{"user"|"session"|"task"|"other":{"requests","input","cache_write","cache_read","output"}}`,
`"tools":{"<tool name>":{"calls","result_tokens","large_results"}}`, `"repeat_reads":n`.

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
- **Tools.** Each `tool_use` item of an `assistant` line is a call of its `name`, in the hour
  of its line; each `tool_result` item of a `user` line is a result, in the hour of its line,
  of the tool its `tool_use_id` names among the last 256 calls read from the same file
  (`unknown` when that call was not read in this pass, as after a resumed read). Its size is
  the bytes of its `content` text, or of the content as compact JSON when that is not one
  string; `result_tokens` is that divided by 4, and a result over 10,000 of those is one of
  `large_results`. A call and a result are each known by their ids in the ledger, so a copy
  in a fork counts once. Like helpers, a session keeps at most 100 tool names apart; the calls
  and results of any later name are summed under `more`, so a transcript naming thousands of
  tools cannot grow the file toward its cap.
- **Repeated reads.** A `Read` call's `input.file_path` is hashed (FNV-1a) at once and only
  the hash is kept, in the session's set of files read. A call on a file in the set is a
  repeat, counted in the hour of the call; helpers' reads count toward their session. The set
  holds at most 4,096 files: past that a new file is not remembered and its later reads are
  not repeats, so a session that reads many thousands cannot grow the file without bound.
- **Names.** Labels, models and tool names are kept only if 1 to 64 bytes of ASCII letters, digits and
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
  `helpers` and `tools` are missing, their `context` counts and `repeat_reads` are 0, their
  tokens are under no `started_by` kind, and a file read before it is not known as read. A window reaching back before the upgrade undercounts all three, while
  the row's totals and models still include those hours. Transcripts are not read again.
- Size: measured by encoding a hand-made history of 800 sessions with 20 hourly buckets
  each (1.91 MB). Giving each bucket two helpers, two starters and context counts made it
  6.61 MB, about 294 bytes per bucket (119 without the helpers); adding three tools per bucket
  and 50 files read per session made it 8.31 MB. Each counted tool call and result also adds
  one id to its file's ledger, 19 bytes in the file, as a reply does: a session that calls a
  tool for most replies roughly doubles to triples its ids, which are most of a large file
  (about 3 MB of record 0045's 3.4 MB probe). The 64 MiB cap is unchanged and stays far off.
