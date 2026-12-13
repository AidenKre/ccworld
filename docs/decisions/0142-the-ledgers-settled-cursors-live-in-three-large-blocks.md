# 0142. The ledger's settled cursors live in three large blocks

Date: 2026-12-13
Status: accepted

## Context

After a load the ledger held one map entry for each of 7,700 files: a B-tree node, a path
string, a session string and an id set each, about 24,000 small blocks. Small blocks left
between the temporaries of a load stay in the process's footprint, and the allocator cannot
give them back.

## Decision

Cursors of files not being read are `tokens::packed::Settled`: a `Vec<Record>` (numbers, a
flag byte and spans), one byte block holding every path and session name, and one `Vec<u64>`
holding every id. Records are in the order of `Path`, so a lookup is a binary search; a
session name equal to the previous record's is stored once.

A file being read or written is thawed into a small `BTreeMap` of ordinary cursors (at most
512, then all are folded back; `Ledger::rest` folds too). Folding updates a record in place;
ids that grew move to the end of the block, what they leave behind is closed up when it passes
a quarter. A record keeps `last_counted`, since a top-up may arrive in a later cycle.

The file reader gives its cursors to a `Packer`, which appends in order and falls back to a map
on the first one out of order or twice (the last of a path wins, as before). The three blocks
are reserved for the most a 64 MB file can hold and never trimmed: reserved room not written to
costs no footprint, while trimming (`shrink_to`) moves the block on macOS and leaves the old
pages in the footprint (measured: 2.2 MB more).

## Alternatives

- **Keep the map, shrink each string.** Still about 24,000 blocks.
- **Trim after loading.** Costs 2.2 MB of footprint, as above.
- **Paths with their shared directory stored once.** Smaller text (1.3 MB of the 5.2 MB), but a
  binary search would have to rebuild paths. Not done.

## Consequences

- Counting, the saved bytes (in the order of the paths) and what a load accepts are as before.
- Unix only: paths are bytes (`OsStrExt`), as the ingest already is.
- Figures on a synthetic history of 344,748 ids over 7,700 files (release build, Apple M4 Pro,
  macOS, with the windowed loader): live ledger 7.0 MB in 24,386 blocks before, 5.2 MB in 6
  after (the filter is a further 0.5 MB); footprint over a load 8.3 to 8.7 MB before, 6.7 to
  6.9 MB after; a load takes 43 ms instead of 52. The synthetic history has little
  fragmentation to remove; one with more should gain more.
- The reserved room (88 MB of capacity for the three blocks) is known to stay untouched
  because only the first `len` elements of a block are ever written: appends write at `len`, a
  fold closes up within the block and only truncates, and nothing zero-fills or reads capacity.
  Measured, not assumed: a load with no trim grew the footprint by 6.1 to 6.7 MB while the
  capacity was 88 MB, and `footprint` listed the blocks as dirty only for what was written. A
  test holds the addresses of the blocks across folds and drops, so none of them moves.
- Freed large blocks stay in the footprint on macOS for a long time, so a block that grows by
  doubling leaves its old self behind: the reserved room is what avoids that.
