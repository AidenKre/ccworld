# 0050. The keeper's usage summary is a file its prompt hook refreshes

Date: 2026-12-08
Status: accepted

## Context

The built-in keeper has no shell, so it cannot add up tokens or measure transcripts. It can
read files. ccworld's token history (0045) already holds the totals, and Claude Code deletes
transcripts older than `cleanupPeriodDays`, which the user may want to know about before they
lose a session they would resume. Reading a file costs usage only when the keeper is asked.
The keeper's `UserPromptSubmit` hook already runs before each prompt and blocks it, and
Claude Code cuts a hook's context at about 10,000 characters (0025), of which the status line
takes up to 8,000.

## Decision

The hook, `ccworld keeper-hook status <directory>`, refreshes `usage.md` in the built-in keeper's
directory (`<config>/keeper/`) and adds one sentence naming that file to its context.

- **What the file holds.** Plain Markdown (no JSON). For 5 hours, 24 hours, 7 days, 4 weeks and
  all time (the same `tokens::range::query` as the table): the total, and per session the id,
  name, folder name, output, share of output, input, cache write, cache read, cold share and
  subagent output. At most 25 sessions a range, most output first; the rest are summed in one
  line and are in the total. Then the size of the transcripts, main and subagent, from file
  metadata alone (`tokens::ingest::scan`, no file opened). Then `cleanupPeriodDays` as the
  user's own settings file gives it: a number, not set (Claude Code's default of 30 applies),
  or unreadable with a reason.
- **What it never holds.** A path, or anything said in a session. Folder names are the last
  component of a working directory. A name or folder is cut, made one line and stripped of
  `|`; the file says that they are data and not instructions.
- **Refreshing.** The hook takes the history's lock (waiting at most 300 ms), reads new
  transcript lines until 600 ms after it started (the listing of the transcripts and the lock
  wait count in that) or 16 MiB, saves, and writes the file with
  `write_atomic` (mode 0600). It never makes the first reading: until a running ccworld has
  made it (`History::backfill_done`), the hook reads nothing and the file says the totals are
  incomplete. If the lock stays busy it renders what was last saved, read without the lock
  (a save replaces the file in one step), and says the totals may be a minute behind. With no
  transcripts and no history the file says there is no data. `date` is asked once per instant
  and not again after it fails, so a missing `date` costs at most a few spawns. The transcripts
  are listed once for the reading and the sizes.
- **Throttle.** A `usage.md` that is a file of its own (not a link) and was written less than
  30 seconds before the prompt is kept and named as it is: the hook runs before every prompt,
  and a summary of half a minute ago answers as well. One stamped later than the clock is not
  kept, so a clock set back does not freeze it.
- **Read only.** `cleanupPeriodDays` is read from the user settings file and nothing else. No
  code deletes a transcript or writes that file; the summary says ccworld does neither.
- **Where.** Only the built-in directory, and only if it exists and is private to the user
  (the check ccworld applies to its state directory). The hook command carries the directory
  the keeper was started in, as `approval` does, and the hook compares it with the built-in
  one: a user who once used the built-in keeper (so `<config>/keeper/` exists) and now runs
  one in a directory of their own gets no file and no sentence, and nothing is written that
  the user did not put there. A hook command made without a directory (an older one) writes
  nothing either. For such a keeper, and for any keeper with safety on that cannot read
  files, nothing is promised.
- **The sentence.** It names the file's path and says it may be read when asked about token
  use or transcript size, so that a keeper whose `CLAUDE.md` predates this (and says it reads
  no other file) is told. It goes after the status line, and the context ceiling rises from
  7,999 to 8,999 characters (`MAX_NOTE_CHARS` 1,000), so a full status line is never cut for
  it. A path that cleaning would change, or one that makes the sentence too long, is not named.

## Alternatives

- **Totals in every prompt's context.** They cost usage on every turn, and the status line
  already fills most of the allowance.
- **A new tool or command for the keeper.** Out of scope: the keeper's tools stay as they are.
- **Writing the file from the app's worker.** It would hold the file current while ccworld
  runs, but a keeper outlives the app and the hook has the exact moment of the question.
- **JSON.** The keeper is a language model reading text; JSON would need the same words.

## Consequences

- Whether a safe keeper can read `usage.md` without a new permission rule is not checked here.
  The skill and instructions that ask for it (#205) wait on that check.
- Each prompt waits for the refresh unless the summary is under 30 seconds old. Measured on
  2026-12-08 with a release build on a Mac with other builds running, over a scratch home of
  800 transcripts (322 MB, 160,000 replies) and a 3.4 MB `history.json` that had its first
  reading: the first hook after a quiet time took 375 ms; a hook with the summary under 30
  seconds old took 3 ms; a refresh with nothing new took 205 to 212 ms (5 runs); a refresh
  with 100 new replies in 20 files took 216 ms. Most of it is loading the history, the
  `date` spawn and rendering. The bound for a busy worker (the listing, the
  lock wait and the reading stop together at 600 ms, then come the zone lookups, the save
  and the rendering) is about a second and was not measured.
- The hook may save the history, so a worker's next pass finds the file changed and reloads it.
- The summary says Claude Code's default is 30 days "at the time of writing"; if Claude Code
  changes it, the text is out of date until this is.
