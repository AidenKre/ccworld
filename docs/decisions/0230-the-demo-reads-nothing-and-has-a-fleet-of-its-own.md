# 0230. The demo reads nothing and has a fleet and a loop of its own

Date: 2026-12-24
Status: accepted; adds to 0099 and 0139

## Context
Seeing one ship took a line in `kitty.conf`, `ccworld setup` and a Claude Code session.
`ccworld demo` is for somebody who has done none of that and has not decided to trust ccworld.

## Decision
The demo reads and writes none of the person's files: no settings, state folder, transcripts or
hooks. It opens no socket, asks the terminal nothing by remote control and sends no
notification. The terminal is opened with an entry that names no socket, `PATH`, to find
`stty`, and `TERM`, `TERM_PROGRAM`, `KITTY_WINDOW_ID` and `CCWORLD_BLOCKS`, which say what
kind of terminal it is (0210). `date` is asked once for the time zone, so that the made-up reset times read as the
person's clock. What every command does before it starts (the short-lived probe file that learns the
user id) it does too.

It draws through `Composer` and the terminal adapter, from a made-up fleet that is a pure
function of time, in a loop of its own.

## Alternatives
- **Feed `App` from made-up sources.** `App` is built from a names file, a settings file and
  sources that read folders; each would need a second form that does not, and a mistake in one
  would read the person's files.
- **Use the bench's fleets.** They are only in a dev build (0139), and their names and states
  were chosen to cost the most, not to be looked at.
- **Read the person's settings.** A clock style or snow level is not worth the promise.

## Consequences
The demo does not learn whether its tab is hidden, which takes remote control (0099), so it
goes on drawing behind another tab. It stops for a terminal that does not read (0190) and in a
window too small, as a run does. `n` and `?` work as in a run. Keys that open a screen about real
sessions, the porthole among them, say they are not part of it. A change to how a run draws a frame has to be looked at in the demo's loop too.
