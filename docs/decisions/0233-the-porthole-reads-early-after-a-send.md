# 0233. The porthole reads early after a send, and between ticks while the screen changes

Date: 2026-12-29
Status: accepted; amends 0195 and 0202

## Context

Typing through the porthole felt slow. The screen was read once, 60 ms after a send, and each
further key put that read off, so steady typing left the picture still. A changing screen was
read at most once a tick, 5 a second.

## Decision

After keys or a paste the porthole's thread reads 5, 12, 25 and 40 ms after the latest send
and last at 60 ms. A read already due is not put off by another send, and goes ahead of a send
or scroll still queued, one read between two of them: a key waits for at most one read, and keys
that arrive faster than kitty takes them still show. The reads stop at a
change seen 20 ms or more after the latest send. Only a changed screen is passed on, told by
a hash of it, the only thing kept of it.

While the screen changes the app asks again 80 ms after each answer, between ticks, and
doubles that for each answer that changes nothing, down to record 0195's once a second. Every
changed screen is drawn at once, under the cap on frames drawn for keys (record 0120). A key
that goes to a session draws no frame of its own, which would hold back the one that shows
what it did.

The rule of [record 0202](0202-scrolling-from-the-porthole-is-a-closed-set-of-steps.md) that a
step counts as drawn only 60 ms after it was sent is unchanged, and a step not yet drawn is
owed a read once it is.

## Alternatives

- **A shorter single settle time.** A program slower than it would not be seen until the next
  read.
- **Read at a fixed high rate while open.** A quiet screen would cost as much as a busy one.
- **kitty telling us of a change.** Its remote control has no such notice.

## Consequences

- A streaming session is read and drawn about 12 times a second instead of 5, and costs
  ccworld and kitty more CPU while its porthole is open. A closed porthole costs nothing.
- Each typed key costs a few reads instead of one.
