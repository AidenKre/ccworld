# 0151. Settled reply ids live in an unnamed file

Date: 2026-12-14
Status: accepted

## Context

Every reply id stays held for the whole run: at 345,000 ids, 2.76 MB of a footprint over its
15 MB budget. They are read seldom: in 92 passes of a 20 minute run the filter never answered
"maybe", and at most 4 cursors a pass were read back.

## Decision

The process that draws keeps the settled cursors' ids in a file of `<state>/tokens/`, created
0600 and unlinked at once, read and written with `FileExt`. It is not saved state:
`history.json` is unchanged. The records, paths, filter and live cursors stay in memory.

- No index. A "maybe" reads the records' sets, those lying end to end together, at most
  32 KB at once unless one set is longer, and no id that no record points at. After 4 such
  searches in a pass, found or not, the ledger copies all ids into one sorted block, which it
  drops at the end of the pass. Ids in memory keep the 1,024 finds of record 0141.
- Ids are written as a load decodes them, so memory does not hold them all. A file with
  paths out of order or twice (edited by hand) is the exception: the load collects every
  cursor in a map first.
- A first reading that began with no saved file keeps them in memory until it ends. One
  taken up from a saved file, after a restart or a reload part way, has them filed by that
  load.
- A write that fails, or a file that cannot be made, leaves them in memory.
- A read that fails marks the ledger broken: nothing from it is shown or saved, and the next
  pass loads the history again.
- The keeper's hook and short commands keep them in memory.

## Alternatives

- A sorted index with a sparse index and a write buffer: fewer bytes read on a "maybe", but
  more to keep right, for reads that steady running does not make.
- `mmap`: needs `unsafe` or a dependency, and pages touched count against the process.

## Consequences

- What one pass reads, in multiples of the ids (2.76 MB at 345,000, from the page cache):
  at most 5 for looking ids up (4 searches and the copy) and 1 to save; 1 more to build the
  filter again, when it fills or files are forgotten; and 1 more, with as much written, each
  time the block is closed up: when files are forgotten, or when cursors are folded back and
  moved ids have left more than a quarter of the block behind.
- A save holds a stretch of at most 32 KB (or the longest set) and a copy of one set, never
  all of them.
- A filter at its fullest takes about one new id in 120 for a "maybe" (a real run of 92
  passes had none). Four searches rather than one before the copy: of passes over 50 new ids,
  6 in 100 have two such and one in 15,000 has five. A pass that reads thousands of new ids,
  or a resumed session copied from many files, does make the copy, and macOS may keep its
  2.76 MB in the footprint until the next start, as it may the block a first reading held.
  Neither is measured.
- A full disk costs memory, not numbers.
- If an earlier pass counted and had not yet saved when a read fails, those counts are read
  again from the transcripts, and a transcript deleted meanwhile loses its tokens, which ids
  held in memory would have kept. A read error that persists keeps the totals hidden: there
  is no fallback to memory.
- Measured 2026-12-14 at 680x200, copies side by side for 600 s, mean footprint: 17.2 to 17.4
  MB before and 14.3 to 14.4 MB after on the allocator of record 0149; 25.6 to 26.1 MB before
  and 22.8 MB after on main. CPU was not higher.
