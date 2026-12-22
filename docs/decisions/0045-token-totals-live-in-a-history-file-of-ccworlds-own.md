# 0045. Token totals live in a history file of ccworld's own, counted once by reply id

Date: 2026-12-08
Status: accepted; the save every 30 s after the first reading is superseded by 0173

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

## Addendum: reading the transcripts (#200)

`tokens::ingest` reads, `tokens::worker` runs it on its own thread, and `app/state/tokens.rs`
takes the result; the file format and the lock above are unchanged.

- **One pass.** List every transcript (`<project>/<session>.jsonl`, and the agent files below
  `<project>/<session>/subagents`, found from the folders so that a subagent's file whose
  session file is gone is still read). Take the lock, adopt the file if another writer saved
  since this one's last load or save (and drop the kept readers, whose places are then ahead
  of the ledger's), read, fold, save if anything changed, unlock. With no transcripts and no
  file the pass returns before taking the lock, so nothing, not even `tokens/`, is created.
- **Budget.** A pass reads at most 8 MiB or 150 ms, files created earliest first, and then the
  thread sleeps 50 ms; once everything is read it looks every 10 s. Passes that cannot run (the
  lock is busy, or a pass fails) double the sleep each time up to the 10 s one, and a failed
  pass after it read still sends what it holds. Oldest first, by creation time and not by the
  last write: a fork or a resumed session starts as a copy of its original's replies, and a
  reply is credited to the first file read that holds it, so the original, which live reading
  also credits, must be read first. The cost is that the recent ranges fill last during the
  first reading, which takes seconds (the probe below). Where the file system keeps no creation
  time the last write stands in for it, and a tie goes to the path. A pass always reads at least one
  line of its first file, so a budget below a line (or a line longer than the budget) still
  progresses, also for a restarted reader. A snapshot goes to the app when the totals or the
  progress changed, at most every 2 s.
- **Not delaying the first frame.** The thread is started from `run_fleet` and the drawing
  thread only does a `try_iter` on a channel; `bench` does not start it, so the benchmarks in
  CONSTRAINTS.md are unchanged.
- **Unchanged files.** A cursor holds the file's length and mtime from the listing, saved only
  when the file was read to its end, so a file cut off by the budget looks changed at the
  next listing. A file whose (length, mtime) match is not opened.
- **Order of forgetting.** Changed files are read first; `forget_missing` runs only after a pass
  that read every changed file to its end. A copy (fork or resume) made while ccworld was off
  holds the same ids as its original, and the original's cursor must still be there when the
  copy is read, or the copy's replies would be counted again. The present set is the listing
  plus every unlisted cursor path whose stat does not say "not found" (a listed file is not
  stat-ed again: that would be one stat per transcript at every whole pass): a folder that
  cannot be entered, a failing disk or an unmounted volume must not make every cursor
  forgotten and every reply counted again. Files are read in the order they were created, not
  last written: a fork's original written again after the fork was made still comes first.
- **Replaced and shortened files.** A different inode, or a length below the saved offset, starts
  the file over: position, stream state and reader are reset (so its first request is not
  judged), while its ids stay, so known replies are not counted again.
- **Kept readers.** A (`Tail`, `ReplyReader`) pair is kept between passes for a file written in
  the last ten minutes, so a later line of a reply that was counted tops it up. After a
  restart the pair is rebuilt from the cursor and a top-up is lost, as recorded above.
- **Unreadable files** count as done, so the progress reaches `Ready`; they are tried again at
  every listing. A file deleted between listing and reading is skipped.
- **Names.** The folder comes from the transcript's `cwd`; setting a folder never wipes a name,
  and an empty name or folder never replaces one.
- **`date`.** `Offsets::try_at` runs `date` once for each instant it has not cached, and caches
  only an answer, so a failed `date` is asked again (after 30 s) and never settles an offset. A
  fold asks about at most 16 instants (`FOLD_LOOKUPS`), oldest first, and stops asking after the
  first failure: an hour not answered for stays hourly and is folded by a later pass, and
  nothing is folded by a guessed offset. A zone changes offset at most once in a day, so for a
  UTC day with more than two hours to place the fold asks about the day's first and last hour and,
  if they agree, uses that offset for the day (a month is about 60 instants, not 720); a day on
  which they differ is asked about hour by hour. The worker remembers every answer (cleared at
  4,096), the cutoff is asked about at the start of its hour, and only hours within two days of
  the cutoff or older are asked about. The pass asks while it holds the lock, so the limit keeps
  that to about 16 spawns of 5 ms.
- **Save cadence.** The whole file is rewritten, so a pass saves at most every 5 s while the
  transcripts are first read and every 30 s after, plus at the first pass that has anything,
  when the first reading ends, and when the worker stops (unless another writer saved since,
  in which case what was held is dropped and read again). What is lost to a crash is read again.
- **Save errors.** A failed save leaves the totals in memory and is tried again at the next
  pass; one refused as too large (`FileTooLarge`) is not tried again until files vanish.
- **Why not `AppParts`.** The worker is started in `run_fleet` and given to the app with
  `with_tokens`, as the keeper's launcher is, so that the benchmarks, which build `AppParts`
  themselves, start no thread.

### Measured (2026-12-08, release build, a Mac with other builds running)

A probe outside the repository called one pass at a time, without the 50 ms naps, over a tree
in a scratch home: 800 session files and 100 agent files, 394 MB, 161,600 replies, half of
the lines being user lines.

| What | Value |
|---|---|
| First pass (8 MiB, 18 files) | 27 to 30 ms, with its save |
| Whole first reading | 49 passes, 0.93 to 0.97 s of work (about 3.4 s with the naps), longest pass 40 to 56 ms |
| Idle pass (900 files listed, none opened) | 5.4 to 6.5 ms |
| Peak resident memory of the probe | 37.4 to 37.9 MB (`/usr/bin/time -l`): the 161,600 ids and cursors, one 8 MiB chunk and its lines |
| `history.json` | 3.4 MB |

The ids add to the process's resident memory, as flagged when this was planned: ccworld's
own figure in CONSTRAINTS.md (26.5 MB) will grow by up to the ledger and one chunk for a
history of this size, and is not changed here.

## Addendum: ranges (#201)

`tokens::range::query` sums the history for the table and the keeper's summary, and is pure.

- **Steps.** Thirty, in order: 1 h to 12 h, 15, 18, 21 and 24 h, 2 d to 7 d, 2, 3 and 4 weeks,
  2, 3, 6 and 12 months as 60, 90, 180 and 365 days, and all. The default is 5 h. A `Range` is
  an index into that list, so a step that does not exist cannot be made, and `[` and `]` stop
  at the ends.
- **Hourly ranges** (up to 7 days) sum hourly totals from the start of the current hour less
  the range's hours: `1h` is the current, partly gone hour and the one before it, so just
  after the hour it shows a little more than an hour. The label says `1h`; the table may say
  since when. Seven days is 168 hours before the current one, inside the 8 days kept hourly.
- **Longer ranges** sum the day totals from the local day `n - 1` days before today, and the
  hourly totals from that local midnight on: folding happens only once a pass has read every
  file, so a day can still be partly in hours. The two are disjoint, so nothing counts twice.
- **Shares** are integer thousandths, rounded to the nearest, and empty (`None`, not 0) when
  there is nothing to divide: no output in the range for a share, no counted request for the
  cold share. Rows with all-zero totals are left out; ended sessions and the keeper are in;
  rows are most output first, then by session id; the total row is the sum of the rows.
- **How far back.** `covers_from_s` is the history's earliest instant; `short` says the range
  begins before it, never for `all`.
- **The time zone** is asked a handful of times, however many buckets or sessions there are
  (today, the range's first midnight, the earliest day of all sessions: found first, then asked
  about once), since the caller's answer may run `date`, and on the table's thread.
- **Where a local day begins** is the first instant the clock reads its midnight, not the
  UTC midnight less the offset at the UTC midnight, which is an hour out on a day the clocks
  change (Sydney, 2026-04-05 and 2026-10-04). The offsets at the two ends of what a midnight
  can be (14 hours before and 12 after its reading as UTC) are asked; where they differ, each
  candidate is kept only if its own offset holds at it. A midnight read twice is the first
  reading, and one the clocks skip is where they jump. That is two answers a day, four on a
  day of a change.
