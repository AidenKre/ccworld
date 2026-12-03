# 0005. Raw mode and the terminal size come from running `stty`

Date: 2026-12-03
Status: accepted

## Context

A full-screen program has to switch the terminal to raw mode, put it back on the way out,
and learn the window size. In Rust that means `termios` and `ioctl` calls, which the standard
library does not offer, and `unsafe_code` is forbidden in this workspace (CONSTRAINTS.md). The
dependency tree has no external crate, and every addition is reported for approval.

ccworld needs these calls about four times a run: save the settings, switch to raw, read the
size once at start, restore. Later resizes arrive in-band through kitty's mode 2048, so the
size is never polled.

## Decision

`crates/term/src/tty.rs` runs `stty` as a child process: `stty -g` to save, `stty raw -echo`
to switch, `stty <saved>` to restore, `stty size` for the size. The program is the first
`stty` in an absolute directory on PATH, else `/bin/stty`; NixOS has no `/bin/stty`, which
is why PATH comes first. With neither, opening the terminal fails with words saying stty was
not found. Every call goes through `run_with_deadline` (2 s), so a wedged terminal cannot hang
start-up or the restore.

`Drop` restores the terminal on every exit path, which needs unwinding, so the release profile
must never set `panic = "abort"`; a panic hook restores it as well.

## Alternatives

- **crossterm or termion.** Each does raw mode, size and much more ccworld already does
  itself (input decoding, output), and brings several crates with it (crossterm pulls in
  `mio`, `signal-hook`, `parking_lot` and others). Too much weight and trust for four calls.
- **libc.** One crate, but every call is `unsafe`, which the workspace forbids.
- **rustix** with `default-features = false, features = ["termios", "process", "std"]`.
  Safe wrappers over the same calls, no child processes. It is the pre-vetted fallback: the
  one to propose if spawning `stty` ever proves too costly or unavailable.

## Consequences

No dependency and no unsafe code. Each call costs a process spawn, a few milliseconds, four
times a run. Every test drives the functions through a fake `Runner`; none starts the real
`stty` against a terminal. A system without `stty` cannot run ccworld, and says so. Revisit if
ccworld must change terminal modes often, or must run where processes cannot be spawned.
