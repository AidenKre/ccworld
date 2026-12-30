# 0234. While typing, clicks go to the session

Date: 2026-12-29
Status: accepted; amends 0196 and 0202

## Context

Claude Code's fullscreen interface can be clicked, and the porthole could not pass a click on.
[Record 0202](0202-scrolling-from-the-porthole-is-a-closed-set-of-steps.md) left mouse
reporting off because it takes clicking and selecting from ccworld's own window. The owner now
wants the clicks, which matters more while typing into a session.

## Decision

While typing, and only then, ccworld turns on button reports (1000) in the SGR form (1006) on
its own window, and turns them off however typing ends and in the bytes that leave the full
screen.

A button going down on the part of the box that shows the screen is typed into the session's
window as the SGR report of the cell shown there; its release follows, at the last such cell
if the pointer left the box. A click passes the checks of a typed key (record 0196), and is
sent only while `ls` says the window is on the alternate screen and has that cell. Movement is
not reported, so nothing is dragged.

The wheel scrolls as it does while looking: the box's view first, then steps to the session.
A typed key puts the box's view back at the bottom.

## Alternatives

- **Mouse reports for the whole time the box is open.** Looking would lose selecting and gain
  nothing.
- **Send the wheel's report at the pointer's cell.** It would be a second way to scroll, with
  its own account of where the session is.
- **Ask whether the program reads the mouse.** kitty's `ls` does not say.

## Consequences

- While typing, selecting text in ccworld's window needs Shift, as in any program that reads
  the mouse.
- A program on the alternate screen that does not read the mouse, such as an editor the
  session opened, has the report's bytes typed into it.
- Typing that ends while a button is down leaves the program without its release.
