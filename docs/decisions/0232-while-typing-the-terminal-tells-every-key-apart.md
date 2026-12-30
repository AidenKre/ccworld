# 0232. While typing, the terminal tells every key apart

Date: 2026-12-29
Status: accepted; amends 0196

## Context

In the legacy form a terminal sends Option-Return as Escape and then Return, so a session
whose person sends a message with Option-Return got an Escape and a new line. Shift-Return
arrives as Return, and Delete, Home and Option combinations were not passed on.

## Decision

While typing into a session, and only then, ccworld pushes the disambiguate flag of
[kitty's keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/) on its own
window, and pops it however typing ends. The bytes that leave the full screen pop it too, so
no way out of ccworld leaves it on: the terminal keeps one stack for the alternate screen and
popping an empty one does nothing.

A key with modifiers is sent with kitty's `send-key` under its name (`alt+enter`), so that
kitty encodes it as the program in that window has asked keys to be. Text that Option makes a
character of arrives as text and is sent as text.

`CSI u` is decoded outside typing as well, to what the same key meant as older bytes, for a
key already on its way when the flag is popped. Where the terminal ignores the protocol, ESC
and then Return, Backspace or a printable byte in one read is that key with Alt while typing.

## Alternatives

- **The flag on for the whole run.** Every key ccworld takes for itself would arrive in a new
  form for nothing.
- **Only the ESC-prefix reading.** Shift-Return and Ctrl-Return would still be Return.
- **Pass the bytes through to the session.** A program that asked for another form of keys
  would get the wrong one.

## Consequences

- `send-key` cannot name the character Shift gives, so a program that has not asked for the
  protocol gets Alt-Shift-letter as a `CSI u` sequence.
- Without the "report alternate keys" flag a control key on a layout that is not Latin is
  named by that layout's character.
- A kill that cannot be caught can leave the flag on the alternate screen, as it leaves the
  alternate screen itself; `reset` undoes both.
