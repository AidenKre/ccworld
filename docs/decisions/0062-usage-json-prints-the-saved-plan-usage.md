# 0062. `ccworld usage --json` prints the saved plan usage and never fails

Date: 2026-12-09
Status: accepted

## Context

The status line wrapper saves account-wide plan usage in `statusline/`, one file
per session. A script that wants to warn at usage thresholds can neither read those private
files nor take over the status line, which has one slot and is already wrapped. Scripts will
parse what the command prints, so its shape is an interface.

## Decision

`ccworld usage --json` prints one line, exit 0:

```json
{"five_hour":{"used_percentage":61,"resets_at":1765300000},"seven_day":{"used_percentage":5,"resets_at":1765800000},"age_ms":3000}
```

- `used_percentage` is a whole number, rounded from what Claude Code reports; `resets_at` is
  Unix epoch seconds; `age_ms` is milliseconds.
- A window is left out when the snapshot has none; `age_ms` is how long ago the snapshot was
  taken, never negative.
- Both windows share the one snapshot's age, and a newer snapshot that carries only
  `seven_day` can leave `five_hour` out although an older one had it, because the newest
  snapshot with any window wins whole.
- With sessions on different accounts the newest snapshot wins, whichever account it is.
- It prints `{}` when nothing usable is saved, when there is no state directory, and when
  `HOME` is not usable. When the state directory is not private to the user it prints `{}`
  too, and also one line on standard error (`ccworld: state directory is not private to you;
  plan usage not read`), so a script can tell a refusal from no data. It never creates or
  removes a file, and starts neither the log nor the profiler.
- A window whose `resets_at` has passed is printed as saved: the reader has both the reset
  time and the age to judge it.

## Alternatives

- **An error exit when there is no state.** A polling script would have to tell "no data"
  from "broken" by exit code; `{}` already says no data, and the one failure worth naming
  (an unsafe state directory) is a reason to read nothing, so it gets a line on standard error
  and no exit code.
- **Dropping windows already reset, as the fleet view does.** That hides a fact the script
  can decide on better than ccworld can.
- **Thresholds or alerts inside ccworld.** Out of scope: scripts own the policy.

## Consequences

New fields may be added; a script should ignore ones it does not know. Renaming or removing
one breaks scripts, so it needs a new decision.
