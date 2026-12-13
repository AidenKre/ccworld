# 0141. The ledger answers for all reply ids from a filter, and keeps no second copy

Date: 2026-12-12
Status: accepted

## Context

A reply counts if no transcript's cursor holds its id (record 0045). To answer that without
searching every cursor, the ledger held the ids of all of them a second time: about 3.9 MB of a
16 MB live heap, for 344,000 ids over 7,700 files.

## Decision

The ledger holds a Bloom filter of the ids (`tokens::ids::Union`, 7 probes, 10 bits an id when
it is fullest and up to 40 just after it grew). Its "no" is final. A "maybe" is checked against
the cursors: the file being read, a copy of the one file the last search found its id in, then
all of them. After 1,024 searches of all of them that found their id, a full copy of the ids is
built, and dropped when a pass has read everything.

## Alternatives

- **The filter and searches alone.** A search of 7,700 cursors takes 24 us on average when it
  finds its id, about twice that when not. Ids spread over many files would cost one each.
- **The full copy whenever anything is read.** It is 5 MB, and macOS keeps those in the
  process's footprint after they are freed.
- **An index of which file holds each id.** No search at all, but several bytes an id.

## Consequences

- Every id must enter a cursor through the ledger: one the filter was not given reads as
  never shown, and its reply is counted again.
- Ids cannot be taken out of the filter, so forgetting a file builds it again from every cursor.
- Figures on a synthetic history of 344,748 ids over 7,700 files (release build, Apple M4 Pro,
  macOS): live heap after a load 10.1 MB before this and the change to exact-size sets, 6.0 MB
  after; the process's footprint grew by 27 MB and by 17 MB over the load. A first reading of
  it takes no longer than before and builds no full copy. The worst case, however the replies
  are spread, is one stretch of 1,024 searches (24 to 50 us each) and one copy (about 10 ms):
  about 50 ms for 10,000 replies already counted, where it took 10.
