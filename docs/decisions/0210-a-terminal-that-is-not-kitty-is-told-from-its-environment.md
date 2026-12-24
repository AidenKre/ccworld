# 0210. A terminal that is not kitty is told from its environment

Date: 2026-12-24
Status: accepted

## Context
ccworld behaves differently outside kitty: the size, the characters and the words about window
switching. Start-up must not wait for answers that will not come, and what kitty is sent must
not change.

## Decision
`ccworld-term`'s `host` module reads it from variables: kitty is `TERM=xterm-kitty`, or
`KITTY_WINDOW_ID` without another terminal's `TERM_PROGRAM`. Outside kitty a size change is
learnt from `SIGWINCH` and `stty size`, because the in-band report (mode 2048) that kitty sends
is missing from most terminals.

## Alternatives
- Ask the terminal its name (XTVERSION): Terminal.app, Alacritty and Windows Terminal show no
  answer to it, so it would still need the variables, plus a wait.
- `SIGWINCH` everywhere: a second source of the size in kitty, for no gain.

## Consequences
A kitty that hides both variables (over ssh with `TERM` changed) is treated as unknown;
`CCWORLD_BLOCKS=octants` restores its pictures. A new terminal is a line in one list.
