# 0195. The porthole reads one session's screen, and keeps none of it

Date: 2026-12-24
Status: accepted; amended by 0233 and 0240

## Context

To see what a session asks, a person had to switch windows. kitty's remote control, which
ccworld already uses over a socket it checks, has `get-text`
([protocol](https://sw.kovidgoyal.net/kitty/rc_protocol/)). One call on a 42-line window took
0.3 to 0.8 ms. Its reply is text written by whatever runs in that window, escape sequences
included.

## Decision

`p` opens a box with the selected session's screen. A thread of its own asks `get-text` (the
screen, with colours and cursor) for the one window whose foreground holds the session's
pid, and asks `ls` about that window before every read. A call names the window by id: kitty
takes a missing match to mean the window in front. It reads only while the box is open, in
sight and drawn for a terminal that reads (record 0190), 5 times a second while the screen
changes, down to once a second while it does not. Nothing is started until the first `p`.

The reply is untrusted. Only colours and simple attributes (SGR) and the cursor are read from
it; every other sequence and control character is dropped, a character whose width is in doubt
becomes `?`, and a reply, its rows and its columns are capped. The terminal is only ever sent
cells that ccworld draws itself. The text is never logged, saved, profiled or put in an error
message: every failure is a fixed sentence.

## Alternatives

- **Switch windows, as `Enter` does.** Kept. It is what the box is there to save.
- **Read the transcript.** It does not have the permission dialog or what is in the prompt.
- **Pass the escape codes through to the terminal.** A session's screen could then set the
  clipboard, open a link or move the cursor of ccworld's own window.
- **`o` as the key.** Record 0086 keeps `o` free.

## Consequences

The box keeps the bottom rows of a larger window and cuts it on the right. Symbols of unsure
width and scaled text are not shown as they are. Another terminal gets a porthole by
implementing the calls of `Terminal`; until then the box says it cannot and the key hint does
not name it.
