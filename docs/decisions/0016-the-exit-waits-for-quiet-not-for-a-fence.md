# 0016. The exit waits for quiet input, and the panic path does not wait

Date: 2026-12-06
Status: accepted

## Context

A focus report kitty sent just before it handled `LEAVE` can reach standard input after the
terminal's settings were restored, so the shell echoes `^[[O` at its prompt. The same holds
after a panic, where the hook puts the terminal back without the input channel in reach.

## Decision

The normal exit reads input out for up to 20 ms of quiet, at most 200 ms in all, between
`LEAVE` and the restore. The panic hook restores at once and does not drain.

## Alternatives

- Fence the output: send a cursor-position request after `LEAVE` and drain until its reply
  arrives. The terminal answers in order, so nothing it sent earlier can come after. It is
  exact where a quiet window is a guess, and it also gives the panic hook a bounded drain. It
  was left out because it adds a round trip and a reply to decode to every exit; revisit it
  if the stray echo is seen on a loaded machine.

## Consequences

A report delayed by more than 20 ms beyond `LEAVE` can still be echoed on a normal exit, and
one can on a panic. Both are cosmetic and leave the terminal usable.
