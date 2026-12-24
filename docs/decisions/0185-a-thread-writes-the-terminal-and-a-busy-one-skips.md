# 0185. A thread of its own writes to the terminal, and a frame it has no room for is skipped

Date: 2026-12-23
Status: accepted; amended by 0190 (no frame is waited for, and none is composed for a terminal that does not read)

## Context
The main loop wrote to the tty with blocking writes. A terminal can stop reading its output for
minutes: a profile showed two writes that returned after 551 s and 333 s, while a video kept the
display awake and the terminal's window was most likely covered. All that time no session was
polled, no signal was answered and no key was read, and the token worker's snapshots, sent down
an unbounded channel, grew the footprint from 10 to 47 MB. A test on a pseudo-terminal that
nobody reads does the same. The two-second limit of the write only counted "not ready" errors,
which a blocking tty does not give.

## Decision
`tty::outbox` owns the output. Its thread makes the writes, one at a time, and nothing queues
behind one. The caller waits at most 50 ms for a write to end, so a terminal that reads behaves as
before. While a write is under way `present` leaves the frame out and the diff stays against the
last frame handed over, so the next frame after it brings the screen up to date; a frame is always
written whole, so no sequence is cut in two. A notification is refused with `WouldBlock`, and the
app keeps it and sends it once the terminal reads, if its session still needs the person. The
exit waits at most two seconds, then restores the tty settings without the leaving sequences,
which there is no way to deliver. Token snapshots go through a slot that holds only the newest.

## Alternatives
- **`O_NONBLOCK` on the tty.** It is a property of the open file, shared with the shell and every
  child, and would have to be put back on every way out, a kill included. Setting it also needs
  unsafe code or a new dependency.
- **Opening `/dev/tty` a second time, non-blocking.** Not shared, but the flag's value differs by
  system, and without `poll` the rest of a frame could only be retried on a timer.
- **A bounded queue of frames.** It only delays the same stop, and shows old pictures first.

## Consequences
Each write costs two thread wake-ups. A terminal slower than 50 ms a write gets fewer frames
instead of slowing the loop. The process's own exit can still wait for the terminal: a kernel
that drains a controlling tty on the last close holds it, after ccworld's work is done.
`ccworld bench` uses no tty, so it does not see this path.
