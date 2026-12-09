# 0045. Token totals live in a history file of ccworld's own, counted once by reply id

Date: 2026-12-08
Status: accepted

## Context

Claude Code deletes transcripts older than `cleanupPeriodDays` (30 by default), and the token
table offers ranges of a year and more, so ccworld keeps its own totals. A reply must count
once: a resumed or forked session copies earlier replies, with the same `message.id`, into a
new transcript, and ccworld restarts part way through files. Several ccworld windows, and
later the keeper's hook, write the same totals. Nothing of what was said may be kept.

## Decision

`crate::tokens` is the pure model; `claude/tokens_file.rs` alone reads and writes it, as
`<state>/tokens/history.json` (mode 0600, in a private directory).

- **Buckets.** Per session: name, folder (last component of the transcript's `cwd`, never a
  path), keeper flag, and totals of the four token kinds, cold requests, judged requests and
  subagent output. Per UTC hour while the hour's local day ends less than 8 days ago
  (`HOURLY_KEEP_S`), then folded into its local day, kept for ever. The issue asked for 7
  days; 8 keeps a 7-day range whole at any hour. An hour belongs to the local day it starts
  in, by the offset then: a day of a clock change holds 23 or 25 hours, and in a half-hour
  zone the hour across midnight goes to the earlier day. Folding adds to a day, never
  replaces it.
- **Exactly once.** A reply is known by FNV-1a 64 of its `message.id`. Each transcript file
  has a cursor: inode, length, mtime, the offset after its last whole line, its stream state,
  its session and the ids of every reply it has shown. A reply counts only if no cursor holds
  its id; a top-up counts only if the reply read just before it from the same file counted.
  A cursor goes when its file is no longer listed, and with it the ids, so the set stays as
  big as the transcripts that exist. Cursors, ids and totals are saved in one write.
- **Format, version 1.** One JSON object:
  `{"version":1,"backfill_done":b,"sessions":{"<id>":{"name","folder","keeper","hours":{"<UTC hour start s>":[in,cw,cr,out,cold,counted,sub_out]},"days":{"<local day>":[...]}}},"files":{"<path>":{"ino","len","mtime","offset","first","first_side","session","ids":["<16 hex>",...]}}}`.
  A local day is its number of days since 1970-01-01, not `yyyymmdd`, so a range query only
  divides. Unknown fields are ignored; a known field of the wrong shape makes the whole file
  damaged, since a tally kept without its ids, or ids without their tally, would miscount
  for ever.
- **Writers.** Each takes an exclusive `File::lock` on `<state>/tokens/lock`, loads, adds,
  saves with `sys::write_atomic`, unlocks. Loading, saving and setting a file aside happen
  only under the lock.
- **Size.** A save whose text would exceed 64 MiB (the cap `load` applies) is refused with an
  error of kind `FileTooLarge`, and nothing is written: otherwise the next load would set the
  whole history aside as damaged. The writer then keeps counting in memory and offers no
  further saves until the ledger shrinks (files vanish) or the user clears the history; it
  never drops totals to fit.
- **Damage.** A missing file starts empty. An empty, damaged, oversized (over 64 MiB) or
  unknown-version file is renamed to `history.json.bad-<ms>` (the newest three are kept) and
  the history is rebuilt from the transcripts that still exist.

## Alternatives

- **Keeping the message ids as written.** About 30 bytes each instead of 16 hex digits;
  collisions of the hash at a million ids are about 3e-8.
- **One seen-set, not ids per file.** It could never shrink: nothing would say when no
  transcript holds a reply any more.
- **SQLite or another store.** A dependency, for one file rewritten every 30 s at most.
- **Deleting a damaged file.** It may hold the only copy of totals whose transcripts are gone.

## Consequences

- Transcript paths are stored, in the user's own state directory only; they hold no message
  text, and nothing of the file reaches the repository.
- The ids cost memory in the process that reads transcripts: about 16 bytes each, roughly
  100k to 300k with the default 30-day cleanup. They are not handed to the UI.
- A rebuild after a set-aside loses totals older than the oldest transcript left.
- `Ledger::forget_missing` must get a complete listing: a partial one forgets ids and the
  next read counts those replies again.
- A top-up whose reply was read before a restart is lost (a reader resumed mid-file has
  forgotten the reply), a few output tokens at most.
