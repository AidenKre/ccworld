# 0010. SIGTERM, SIGHUP and SIGQUIT set a flag, through `signal-hook`

Date: 2026-12-03
Status: accepted

## Context

An external `kill` (SIGTERM), a closed terminal (SIGHUP) or SIGQUIT ends the process while
the terminal is still in raw mode on the alternate screen. SIGINT and SIGTSTP arrive as keys
in raw mode and are already handled. Installing a handler needs `sigaction`, which is
`unsafe`, and `unsafe_code` is forbidden in this workspace (CONSTRAINTS.md).

## Decision

`crates/term` depends on `signal-hook` 0.4.6 with `default-features = false`, and uses only
its flag API: `register` sets an `AtomicBool` for each of the three signals, once, when the
terminal opens. No restore code runs in a handler. `Terminal::signalled()` reports the flag;
the 5 fps loop sees it within one tick, returns normally, and `Kitty`'s `Drop` restores the
terminal as on any other exit. The crate brings `signal-hook-registry` and `libc`; licence
MIT OR Apache-2.0.

## Alternatives

- **A hand-written `sigaction`.** Needs `unsafe`, which is forbidden.
- **A watchdog child process** that restores the terminal when the parent dies. An extra
  process, races with the parent's own restore, and a second restore path.
- **`crossterm`.** Far more than three signals' worth of code (see 0005).

## Consequences

One small dependency carries the unsafe code. Signals are seen at the next tick (at most
200 ms), not at once. SIGKILL cannot be caught and still leaves the terminal raw.
