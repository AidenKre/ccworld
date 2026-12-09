# 0046. The token table is a box over the picture, with its rows and its choice kept by session id

Date: 2026-12-08
Status: accepted

## Context

The usage table (`u`) shows the totals of record 0045 over the harbour, as the settings screen
shows its rows. It must stay readable at the smallest window (136 x 40) and at 272 x 80, take
keys without a frame waiting on a transcript, and keep up with totals that arrive while it is
open. The owner's limits apply: it never deletes a transcript and never touches Claude Code's
`cleanupPeriodDays`.

## Decision

- **Where.** `ui/tokens.rs` (state and keys), `ui/tokens/draw.rs`, `cols.rs` and `num.rs`;
  `app/state/tokens.rs` holds the open table and works the rows out. `ui` takes a `Table` and a
  progress, and knows nothing of files, the worker or window switching: `Enter` returns
  `TokensAction::Go(id)` and the app asks the terminal.
- **Layout.** A box two cells in from the window, at most 144 x 48, with the columns Session
  (the rest), State 5, Output 6, Share 5, Input 6, Cache write 11, Cache read 10, Cold 4 and
  Subagents 9, two cells apart. At 136 columns the session column is 56 cells, and a wider
  window widens it up to the cap. The sorted column is marked by tone, not a glyph, as the
  headers fill their columns. Below 92 x 15 nothing is drawn.
- **Counts** are cut, not rounded (`999_999` is `999k`), so a count is never shown as more
  than it is and never rolls into the next unit.
- **By id.** The chosen row is a session id, so it stays chosen as new totals reorder the rows;
  when it leaves the table the first row is chosen. The first visible row moves only when the
  chosen row would leave the window.
- **Names.** A live session shows the name the harbour shows for it; an ended one the name the
  history holds, else its folder, else the first 8 characters of its id.
- **Worked out when it changes.** While open, the table is queried again only when the totals
  (by `Arc` identity), the range, the clock's hour or the live sessions with their names
  change, so an idle open table costs one comparison a tick. `date` may run on a change.
- **States.** No data, nothing in this range, reading (with the rows found so far, marked
  incomplete in the title) and a range longer than the history ("data from 3 Nov") each have
  their own words. `Enter` on an ended session puts its reason on the keys line until the next
  key; the app raises no flash.

## Alternatives

- A table sized to its rows: the box would change height as rows arrive. Rejected for a steady
  box.
- Sorting by moving a glyph beside the header: no room, the headers fill their columns.
- Rounding counts to nearest: `999_950` would read `1000k`.

## Consequences

The table adds one frame-sized draw only while open; the benchmarks do not open it. The
README's keys section names `u`; the hint on the bottom border is 100 cells and fits at 136.
