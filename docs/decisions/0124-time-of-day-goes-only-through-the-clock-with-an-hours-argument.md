# 0124. Time of day goes only through the clock with an Hours argument; LocalTime is the seam

Date: 2026-12-12
Status: accepted

## Context
The clock setting (12 or 24 hours, `Hours` in `clock.rs`) must reach every place a time of
day is written: the top bar, ship labels, the detail panel, notices, the token table and the
keeper's label. Before it, each caller formatted its own `HH:MM`, so a 12-hour setting would
have needed a change in each of them and would have missed some. The offset is also not
constant: a reset is written in the offset in force at the reset instant, and a clock change
between now and the reset (Berlin, 2026-03-29 at 01:00 UTC) means "today" must be judged with
each instant in its own offset. Offsets come from `date`, which spawns a process, so they
are cached and must not be asked on every draw.

## Decision
- A time of day is produced only by `clock::time_of_day(epoch_s, offset_s, hours)`, and the
  hour form is always a value passed in, never chosen by the caller. `Hours::` may appear
  only in the setting's own modules and in tests (the architecture test lists them).
- Words that show a time take a `LocalTime` (`ui/text/local.rs`): the offset at a given
  instant, the offset now, and the hour form. It is the seam between the clock and the
  drawing code. Rendering asks for offsets and never runs `date`; the offset function the
  caller passes (`clock::Offsets::at`) is the only place that may.
- The offset is taken per instant. A reset is written in the offset at the reset, and the
  day comparison with now uses each instant's own offset.
- `LocalTime::utc()` is for the bench, the gallery and tests; production code is given the
  real clock by the app.
- `CONSTRAINTS.md`'s architecture rules (`crates/ccworld/tests/architecture.rs`) are
  tripwires: they catch the common spellings (`%H`, `%I`, `%p`, `%M`, `%-`, `:{:02}`, a
  `Hours::` outside its modules, a `LocalTime::utc` outside its places). They do not prove
  the design. A hand-made time written in a new spelling passes until a rule names it.

## Alternatives
- Each caller formats its own time with the setting passed down. Rejected: the 12-hour form
  would be written in several places and each would drift.
- One offset for the whole draw. Rejected: it puts a reset on the wrong day across a clock
  change, which is the case the DST tests pin.
- Calling `date` at render time. Rejected: it spawns a process on the draw thread.

## Consequences
- Adding a new time-of-day word means calling `clock::time_of_day` with the local `hours`
  and the instant's offset, and a test of both forms. The architecture test will flag a
  hand-made `HH:MM` in most spellings.
- Record 0057 says an hour is written `Tue 14:00`. That is the 24-hour form, and it is
  partly superseded for 12-hour mode, where the same hour reads `Tue 2:00 PM`. The 0057
  periods and their share rules are unchanged.
- Not yet enforced: the colon-brace spelling of a time, and the ` AM` and ` PM` words. Both
  would also match existing production and test text (names, token files, the gallery
  caption), so a rule for them needs a decision on scope first. Until then they are judged in
  review.
- A reason to revisit: a third clock form, or a time shown in a second zone. Either would
  change `LocalTime`, not the callers.
