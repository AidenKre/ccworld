# 0190. A frame is handed over without waiting, and none is drawn for a terminal that does not read

Date: 2026-12-23
Status: accepted; amends 0185 and adds to 0099

## Context
Record 0185 gave the writes a thread of their own, but the loop still waited up to 50 ms for each
to end, on the thread that polls and draws: 8.6 ms for one sea frame at 680 x 200. And while a
terminal did not read, every tick still composed a frame that `present` then left out.

## Decision
`present` hands a frame to the writer and returns. A failed write is told by the next `present`,
and the screen then counts as unknown. The one buffer goes to the writer and comes back; a full
draw's room is freed there, and a full draw alone is still waited for (50 ms at most): left
alive while the loop went on, its megabytes kept the footprint 0.85 MB higher for the whole run
(14.36 MB against 13.50 at 680 x 200). Those are the start, a resize and a failed write. Notifications, the start and the exit wait as before, and a
notification first waits out a frame under way, so that the one before it does not refuse it.

A frame that finds a write under way is left out, as before. That now happens to a terminal that
reads, for a few milliseconds after each frame, so an owed key frame waits for the write to end
(looking again after 5 ms) instead of being composed and lost.

The terminal counts as not reading only once a write has been under way for 50 ms, the same
line past which 0185 gave up waiting: a reading terminal takes a frame well within it, and it is
a quarter of a tick. Then ticks, key frames and snow frames compose nothing, as for a hidden
picture (0099), while polls, notices and keys go on, and the ticks count as `hidden_ticks`. An
owed key frame looks again every 50 ms. After a second or more of this every ship is placed at
its slot and effects count as old, as after a hidden tab; a shorter hitch is left to sail.

## Alternatives
- **Wait in `present` for the write before.** The loop would stand still again for what is left
  of a write, and a key's frame would be the one to pay.
- **A queue of one frame.** It needs a second buffer of up to several megabytes and shows an
  older picture than composing when the terminal is ready.
- **Have the writer wake the loop when a write ends.** It saves a few short waits for a message
  on the input channel from the terminal crate's lowest layer.
- **Settle after any stall.** A slow write of 60 ms would make ships jump.

## Consequences
The profile's present phase, and so its frame time and the frame p99 budget, covers the diff
and the hand-over, not the write: figures from before are not comparable. The write's CPU is
still in the process's. Its wall time is measured on the writer thread and shown by
`ccworld profile report` as a figure of its own, outside the frame time and with no budget. A tick whose frame follows another within a write's time shows with the
next frame. A panic on the main thread is now likelier to find a frame half written when the
hook puts the screen back, which can leave stray text behind the message.
