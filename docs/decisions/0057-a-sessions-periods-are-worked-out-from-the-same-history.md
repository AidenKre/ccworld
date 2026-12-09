# 0057. A session's periods are worked out from the same history, one zone question per range

Date: 2026-12-09
Status: accepted

## Context

`d` in the usage table (0046) shows one session's totals period by period. The history (0045)
keeps hourly totals for 8 days and whole local days for older time, so a range over 7 days is
partly hours and partly days. Asking the time zone for each hour would spawn `date` for each
one on the draw thread, up to 192 times for a week of hours.

## Decision

- **One query.** `tokens::range::breakdown` takes the same history, range and clock as the
  table's `query` and returns the periods newest first, with the empty ones left out. Summed,
  they equal that session's row of the table (a test checks it for four ranges).
- **The unit.** Hours for the ranges the table sums from hours (up to 7 days), local days for
  the others. For days, the recent hourly totals are grouped into their local date and added
  to the folded days, since the history holds an hour in one form or the other, never both.
- **The zone.** The offset is asked twice for the whole range, at its first hour and now. If
  the two are equal, one answer serves every hour; if a clock change falls inside, each hour is
  asked for itself, so its label and its date are right in that one week.
- **Share.** A period's share is its part of the session's output in the whole range, not of
  all sessions, because the screen is about one session.
- **The screen.** The detail is a state of the same box (`Detail` in `ui/tokens.rs`), so the
  row chosen and the table's scroll stay where they were and `Esc` returns to them. The app
  works the periods out when the totals, the range, the hour, the live sessions or the opened
  session change, and keeps them with the table.

## Alternatives

- **A group of hours by day in the UI.** It would need the zone in the drawing code.
- **Asking the zone for each hour always.** Right in every case but up to 192 `date` spawns
  for a week on the draw thread when the detail opens.

## Consequences

- During the one week around a clock change, opening the detail of a long range can spawn
  `date` for each hour of that week.
- A range over 7 days groups the recent hours with the offset at the range's first hour when
  the offset at now is the same; a clock change that went and came back within the range, with
  the same offset at both ends, would label the hours between by the ends' offset.
