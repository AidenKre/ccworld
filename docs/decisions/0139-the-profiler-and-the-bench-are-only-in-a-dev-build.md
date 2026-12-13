# 0139. The profiler and the bench are only in a dev build

Date: 2026-12-12
Status: accepted

## Context

`--profile`, `ccworld profile` and `ccworld bench` measure ccworld for whoever works on it. They
were in every install, adding code and commands that somebody who only watches their sessions
has no use for. The two use each other: the bench reads memory and runs the profiler over its
live run, and the profile report takes its budgets from the bench.

## Decision

A cargo feature `dev`, off by default, holds `profile` and `bench` together; `gallery` turns it
on. A build without it refuses `--profile`, `profile` and `bench` with the command that installs
one with it, and ignores `CCWORLD_PROFILE`. `--debug` is in every build.

## Alternatives

- Gating the profiler alone: the bench uses it, so half of it would stay.
- Failing to start when `CCWORLD_PROFILE` is set: a variable left in a shell would stop the app.
- Refusing in code under `cfg(not(feature = "dev"))`: every CI stage compiles with all features,
  so that code would never be compiled or tested there. The refusal is ordinary code that takes
  a `bool`.
- A second binary for the tools: the profiler watches the running app from inside it.

## Consequences

The app tells the profiler of each tick through a small trait it always has (`app::recorder`),
so it names no profiler type and needs no conditional code on the frame loop.

Unit tests compile both modules with or without the feature. The integration tests that need
them say `required-features` or `cfg(feature = "dev")`, so the checks must keep passing
`--all-features`. No stage compiles the default build unless it is linted on its own.
Measuring anything takes a build with `--features dev`.
