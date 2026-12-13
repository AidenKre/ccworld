# 0144. A frame cell is one word and the diff keeps no frame-sized list

Date: 2026-12-12
Status: accepted

## Context

The terminal crate holds two frames (the one being drawn and the one shown) and the app holds a
third while snow is fast. A cell was a 16-byte enum, so two frames at 680x200 were 4.25 MB. The
diff made up to five frame-sized lists for every frame (4.6 MB of allocation at 680x200, 13 to 16
allocations), and the output buffer, doubled by the first full draw to 8 MB at 680x200, was
never given back. The diff was 27 to 31% of a frame's time, most of it comparing 16-byte enums
cell by cell to find the rows that had not changed.

## Decision

- A cell is one `u64`: both colours, bold and a 15-bit code. The code is the character itself for
  everything below U+6000 and for the 256 octants, and one value for `Covered`. Any other
  character and every enlarged cell is kept in a side list of the frame that the word points to.
  A frame with nothing kept elsewhere compares equal by comparing words.
- The diff chooses a plan once: write everything, write the cells whose word differs, write the
  cells that differ by decoded value, or (only when a frame holds an enlarged cell) mark the cells
  to write with a bitset and a pending stack. No plan allocates a frame-sized list in the common
  case, and a row whose words are equal is passed over with one slice compare.
- After a write the adapter gives the output buffer's room back: all of it after a full draw, and
  down to twice the last write (not below 256 KB) after a write that used under a quarter of it.

## Alternatives

- Keeping the 16-byte enum and only dropping the lists: 82 us instead of 116 us at 272x80, but
  the two frames stay at 4.25 MB and the row compare stays at 1.8 to 2 ns a cell.
- Packing the character in 21 bits and each colour in 24: no room left for bold and a marker, and
  the side list would not be rare, since CJK and emoji would still have to go there.
- Swapping the frames instead of copying the new one into the shown one: the copy is 7 us at
  272x80 and 21 us at 680x200, so it was not worth the added contract.

## Consequences

The old writer stays in `diff/tests/legacy.rs` and the frozen tests compare every byte it wrote
with the new one over seeded random frame pairs: wide, enlarged, overlapping, clipped, control
characters, resizes and frames from nothing. A change to the diff or the cell must keep those
passing unchanged. `Frame::cells()` is an iterator, not a slice; code that needs a slice collects
it. A frame full of characters outside the two ranges (a page of CJK) pays for a side list and
compares by decoded value, which is the old cost, not a new one. Production frames hold no
enlarged cell, so the bitset plan is the rare one and is slower than the first writer (138 us
against 116 us at 272x80 with 20 enlarged cells); revisit if the app starts drawing them.
