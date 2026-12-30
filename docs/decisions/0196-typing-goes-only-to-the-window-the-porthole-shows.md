# 0196. Typing goes only to the window the porthole shows

Date: 2026-12-24
Status: accepted; amended by 0232 and 0234

## Context

Answering a session from the porthole means writing into another window, with `send-text` and
`send-key` ([protocol](https://sw.kovidgoyal.net/kitty/rc_protocol/)). A key in the wrong
window can approve a command or run one in a shell.

## Decision

Keys go to a session only after `i` in the open porthole, from ccworld's own keyboard (the
scroll steps of [record 0202](0202-scrolling-from-the-porthole-is-a-closed-set-of-steps.md) are not keys a person types). Each
send names the screen it was typed at, and the thread asks kitty again that the same window
still has the session's pid in its foreground. Any failure drops the window, so that every
key still queued is refused, and nothing is sent twice. Typing ends when the box closes, the
window moves or goes, the session ends, a send or read fails, the window gets too small or
ccworld goes out of sight or its terminal has not read for a second. After any end the
person did not ask for, keys are swallowed until `Esc`, so that the rest of a sentence does
not act as ccworld's commands.

`Ctrl-]` stops typing. `Esc`, `q` and `Ctrl-C` belong to the session.
[Claude Code](https://code.claude.com/docs/en/interactive-mode) does not use `Ctrl-]`, kitty's
default is only `kitty_mod+]` (with Shift), and it arrives as one byte that nothing else
sends but `Ctrl-5`.

A paste goes as one bracketed paste if the program asked for that (`bracketed_paste: auto`),
with every control character but newline, return and tab removed, up to 32 KiB.

## Alternatives

- **`Esc` twice to stop.** Claude Code uses it.
- **Send without asking `ls` first.** A shell left behind by an ended session would get the
  keys.
- **Retry a failed send.** A call that timed out may have arrived.

## Consequences

- The check and the send are two calls. A program that exits between them, within
  milliseconds, leaves that one key to whatever takes the terminal in the same window. No key
  can reach another window.
- What a person answers is the screen as last read, up to a second old, and a dialog may
  have changed since.
- Anything that can use the socket could already type into any window; the porthole gives
  nobody a new power.
- Keys with modifiers are told apart and passed on as
  [record 0232](0232-while-typing-the-terminal-tells-every-key-apart.md) says.
