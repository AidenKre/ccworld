# 0023. `ps`, `sh` and `date` are run by an absolute path found once on PATH

Date: 2026-12-07
Status: accepted

## Context

ccworld runs four programs of the system: `stty` (ADR 0005), `ps` (process liveness on macOS
and the kitty window walk), `sh` (the user's own status line command) and `date` (the UTC
offset). `stty` was already found in the absolute entries of PATH. The other three were run by
bare name, so the operating system searched PATH itself, empty and relative entries included.
An empty entry, or one such as `bin`, means the current directory: a PATH of `:bin:/usr/bin`
in a project someone else can write to runs that project's `bin/sh` as the status line, every
few seconds. A test planting `bin/sh` showed exactly that.

The spec (Paths, "Programs") asks for absolute paths found once at start in the absolute
entries of PATH, with no fallback: none found means that command fails. Only `main.rs` may
read the environment, and `ccworld-term` cannot depend on the app crate.

## Decision

One pure function, `ccworld_term::find_program(name, path_var, exists)`, returns the first
`<dir>/<name>` that exists for the absolute entries of PATH, in order, and `None` otherwise.
`SttyRunner::locate` uses it and keeps its `/bin/stty` fallback. `commands.rs` finds `ps` and
`date` once when the full-screen run starts and `sh` once per status line call, from the
environment `main.rs` gathered; `worker::system_parts` finds the terminal's `ps` once from the
environment it is handed. Each spawn site takes the path, or `None`:

- no `ps`: the liveness probe could not run (R10's failed-probe rule applies), and no kitty
  process is known to be alive;
- no `date`: the offset is unknown, as when `date` fails;
- no `sh`: the status line wrapper still saves the snapshot and exits 1 with no output, as
  when the shell cannot be started.

The user's status line command itself still runs with the user's own PATH; the child's
environment is not cleared.

## Alternatives

- **Pass PATH to every spawn site.** Same safety, more plumbing, and each site would repeat
  the filtering.
- **Fixed directories (`/bin:/usr/bin:/usr/sbin`).** Breaks NixOS, which has none of them;
  that is why `stty` looks on PATH first.
- **A fallback to `/bin/<name>` as for `stty`.** The spec rules it out; a missing program is
  a failure of that command, which every site already handles.

## Consequences

A new spawned program goes through `find_program` and takes `Option<&Path>`. A PATH without
any absolute directory holding `ps` shows no sessions on macOS after three failed probes,
which is the same as `ps` failing today. Revisit if a supported system keeps one of these
programs outside PATH.
