# 0212. A terminal that cannot switch windows says where the session runs

Date: 2026-12-24
Status: accepted

## Context
Outside kitty the top bar showed, for the whole run, that kitty's remote-control socket was not
found, and Enter repeated it. Neither helps someone who does not use kitty.

## Decision
Outside kitty, with no kitty socket named, the status reads `this terminal cannot switch windows:
Enter shows where the session runs` for the first 30 seconds, and a switch answers with the
session's folder and terminal (`that session is in ~/code/x on ttys004`). A session that sits in a
kitty with remote control is still switched to. `ccworld-term` sends the place as the error of
`Input::Switched`, and `host::place` reads it back. `Terminal::switches_windows` is false outside
kitty, and the panel then offers `Enter: where it runs`.

## Alternatives
- A status for the whole run: it takes room from the top bar for something that does not change.
- Saying at each press from a trait method whether switching works: it cannot tell the case where
  one session can be switched to and another cannot, so the answer itself carries the place.

## Consequences
The session's `tty` is read with `ps` (`/proc` on Linux) on the worker thread at each such press.
A backend for another terminal would replace this answer for the sessions it can find.
