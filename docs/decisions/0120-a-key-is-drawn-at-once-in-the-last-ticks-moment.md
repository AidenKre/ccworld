# 0120. A key is drawn at once, in the last tick's moment, at most every 50 ms, more in a big window

Date: 2026-12-11
Status: accepted; superseded in part by 0123 (the snow moves between ticks, and a key's frame keeps it at the moment last shown)

## Context
A key press caused no frame: its effect appeared at the next tick, up to 200 ms later and
100 ms on average, which the owner felt as lag in the cursor. A held key repeats every 30 ms
at the fastest macOS setting. The CPU budget is under 2% of a core.

## Decision
A key or a paste draws a frame at once, or one cap after the last frame drawn for a key. That
frame is composed at the last tick's wall and animation times, so only what the key changed
differs, and the ticks stay where they were (`app::run::redraw`). Keys are not queued: one
flag says a frame is owed, and the frame shows all of them. The cap is 50 ms for every window
up to 16,750 cells and the window's cells / 335 ms above that, to at most a tick: 64 ms at
272 x 80 (21,760 cells), 146 ms at 408 x 120. An early frame costs about 13 million instructions at 408 x 120 and 0.4 ms at
272 x 80, nearly all of it encoding and diffing, which grow with the cells.

Measured with `ccworld bench --live 60 --size S`, 20 sessions, with a one-off patch (not kept)
that makes the bench's terminal send a walk key every 30 ms, the fastest repeat macOS offers.
CPU shares were taken at load average 3 to 9 and vary by 2x between runs, so the instructions
the process retired are given as well:

| size, cap | held | CPU, % of a core | instructions | frames in 60 s |
|---|---|---|---|---|
| 272 x 80, no key | no | 1.30 | 10.5 G | 300 |
| 272 x 80, 50 ms | yes | 1.93 | | 1,355 |
| 272 x 80, 33 ms | yes | 2.93 | | 1,813 |
| 272 x 80, 64 ms | yes | | 16.4 G | 1,150 |
| 408 x 120, no key | no | 1.48 to 1.83 | 13.5 G | 300 |
| 408 x 120, 50 ms | yes | 2.74 to 3.26 | 27.5 G | 1,359 |
| 408 x 120, 100 ms | yes | 3.7 to 4.4 | 21.0 G | |
| 408 x 120, 146 ms | yes | | 18.7 G | 691 |

Holding a key for the whole minute at 30 ms repeat therefore adds about 55% to the process's
instructions at 272 x 80 and 38% at 408 x 120, which is about the 2% budget on a quiet
machine (1.3% and 1.5% with no key). A hand holds a key for seconds, so in use the cost is
far under that. Output while held: 140 to 158 KB a second at 272 x 80 and 265 to 274 KB at
408 x 120, with the mean bytes and changed cells a frame falling, since an early frame writes
only the cursor's change. No tick was late in any run.

## Alternatives
A 33 ms cap, to keep up with every repeat: 2.9% of a core as measured. A single 50 ms cap at every size: 2.7% or more at 408 x 120. Moving the
animation on to the key's own time: every early frame would repaint the sea, the snow and the
ships, multiplying the output. Running the next tick early: it would poll the sessions and ask
the terminal about focus at the key rate. Drawing only for keys that change something: a list
of what a key can change that every new key would have to be added to; a key that changes
nothing costs one frame that writes nothing.

## Consequences
A press is on screen at once, and one within 50 ms of an early frame at the end of that
interval. What a tick has to find out (a session's news, a window switch's answer) still waits
for the tick. The lighthouse's beam starts to glide on the tick after the key. A change that
makes a frame cost much more should measure a held key again.
