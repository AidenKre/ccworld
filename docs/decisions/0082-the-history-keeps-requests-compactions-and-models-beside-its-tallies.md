# 0082. The history keeps requests, compactions and models beside its tallies

Date: 2026-12-10
Status: accepted

## Context

`ccworld tokens --json` (#277, record 0081) gives each session's four token kinds. A usage
report also wants the model split, cold requests, a request count (for cost per reply) and how
often the session compacted (#278). The history file of record 0045 keeps cold and judged
requests, but no model and no count of every reply: a stream's first request, and a request
with no input, are not judged. A tally is an array of exactly seven numbers, and a ccworld
that reads one of another length sets the whole file aside as damaged and rebuilds it from the
transcripts that are left, losing every total older than them. Files saved before this change
exist on users' machines and must load with nothing lost.

## Decision

Each bucket, hourly or daily, may have a `Detail` beside its `Tally`, kept in a new member of
the session's object; the tallies and the version (1) are unchanged:

`"detail":{"hours":{"<UTC hour start s>":D},"days":{"<local day>":D}}`, where
`D = [requests, compactions, {"<model>":[in,cw,cr,out]}]`.

- **Requests** are replies counted: each reply once, by the ledger's ids as record 0045
  counts its tokens. A top-up is not one.
- **Models** are `message.model` as the transcript names it (control characters removed). A
  top-up adds to its reply's model. Only named models are kept: whatever a bucket's tally
  holds beyond their sum is `unknown`, so the parts always add up to the totals. That covers
  everything counted before this change and any reply that names no model. A name is kept only
  if it is 1 to 64 bytes of ASCII letters, digits and `._:@/-`, when read from a transcript and
  when loaded from the file: a name is copied into every hour and day its replies fall in, and
  one line of several MiB could otherwise grow the file past its 64 MiB cap, after which it is
  never saved again. Any other name counts as `unknown`.
- **Compactions** are `system` lines of subtype `compact_boundary` that carry a
  `compactMetadata` object and a `timestamp`: the mark `claude::transcript` already reads a
  compaction's sizes from (`apply_system`, with its hand-written fixtures). Claude Code's
  Agent SDK reference documents the same mark as `SDKCompactBoundaryMessage`, "a conversation
  compaction boundary": `type` `"system"`, `subtype` `"compact_boundary"`, and metadata of a
  `trigger` and the tokens before (in the SDK's own snake case). A line without both a
  metadata object and a time is not counted. A compaction is known by its
  timestamp and its metadata, which a resumed or forked session copies unchanged, hashed into
  the same per-file id set as replies, so it counts once however many files hold it and is
  forgotten with the last of them. A compaction in an hour with no reply makes a detail with
  no tally.
- **Folding** moves an hour's detail into its local day with its tally, adding to what the day
  holds.
- **Loading.** A session without `detail` (an older file) loads with empty details and every
  tally as it was. A detail of the wrong shape makes the file damaged, as any known field
  does. A bucket whose models hold more of a kind than its tally, which no writer makes, loses
  its models (they become `unknown`) and keeps the rest, rather than setting the file aside.

`tokens --json` sums the detail over the same buckets as each row (`tokens::range::details`)
and prints it with the row's cold and judged requests, in the shape record 0081 gives.

## Alternatives

- **More numbers in the tally array.** Smaller, but an older ccworld would set the whole file
  aside, and with it every total whose transcripts are gone.
- **Version 2.** The same loss in an older ccworld, for no gain: version 1 already ignores
  unknown members.
- **Models and counts in `Tally`.** `Tally` is copied by the table on the drawing thread; a
  map in it would allocate there. The detail is read only by the JSON command.
- **Saving `unknown` as a model.** It would have to be kept equal to the remainder on every
  add; computing it when asked cannot disagree with the totals.
- **Keying a compaction by its `uuid`.** Nothing in this repository or the documentation
  says a copy keeps it; the time and metadata are copied as they are.

## Consequences

- An older ccworld reading a new file keeps every tally and id, ignores `detail`, and drops it
  at its next save. Read again by this version, the buckets it wrote or kept have no detail:
  their tokens are `unknown` and their requests and compactions are not counted.
- Requests and compactions count only from the first pass of this version. Hours counted
  before have none, so a window that reaches back before the upgrade undercounts them; the
  tokens of those hours are `unknown`.
- Size: a bucket's detail is about 60 bytes with one model and 115 with two, plus 31 bytes for
  each session's empty `detail`, measured by encoding a hand-made history of 800 sessions with
  20 buckets each (0.86 MB of tallies became 2.65 MB). A bucket without detail is about 50
  bytes, so the buckets' part of the file grows two to three times. The ids, unchanged, are
  most of a large file: in the probe of record 0045 (3.4 MB) they were about 3 MB, so that file
  would grow by well under a megabyte. The 64 MiB cap is unchanged.
- A session whose only detail in a window is a compaction, with no tokens there, has no row,
  as the table shows no row without tokens; the compaction is printed for a window that also
  holds a reply of that session.
- The detail is held in the worker's memory and in each snapshot sent to the app, by the same
  measure. The benchmarks of `CONSTRAINTS.md` start no worker and are unchanged.
