# 0105. The bench measures a matrix of named scenarios

Date: 2026-12-10
Status: accepted

## Context

The bench painted one fleet at 272 x 80 and the full fleet at four sizes. The open sea, which
costs the most bytes, sea ice between none and full, and small fleets had no figure.

## Decision

- A scenario is a window size, a fleet (`empty`, `one`, `four`, `basic`, `full`), a sea
  (`open`, `half`, `frozen`) and a rate, named `<cols>x<rows>/<fleet>/<sea>/<fps>fps`. Its
  figures carry that name. The full fleet is at the plan limit, so it has the frozen sea only.
- The sea is set through the fleet view's plan usage, as the app sets it.
- `ccworld bench --check` and `--json` run the sections and the 52 scenarios of four sizes;
  `--all` adds 680 x 200 and 4000 x 1000. `--quick` and `--scenario` run their scenarios and
  no section. A plain `bench` or `bench --live` runs no scenario: each costs a start-up of 30
  ticks, the tests that run the real command would take minutes each, and the process CPU of a
  live run is measured around the command (README).
- `--json` prints one object: `figures`, each with `key`, `scenario`, `value`, `unit`,
  `limit` and `verdict`, and `not_measured`. Only `--check` makes a broken budget fail.

## Alternatives

- **Replace the `size` and `full` lines with scenarios.** Tests and recorded figures name
  them.
- **A scenario list in a file.** The names would need a format and checks of their own.

## Consequences

A new axis, such as how much snow, is a field of the scenario and a part of its name.
