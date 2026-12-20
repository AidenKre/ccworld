# 0171. An interrupt rests the session at once

Date: 2026-12-20
Status: accepted

## Context
Pressing `Esc` (or `Ctrl+C`, or `Esc` at a permission prompt) ends a turn without a `Stop`
hook. Until now ccworld learned of it only from the session file: once the file had shown
`idle` for `IDLE_FALLBACK_MS` (5 s) with no hook line since, the idle fallback (R15) anchored
the session. With the session directory read every second, an interrupted session went on
showing as working for 5 to 6 s.

Claude Code 2.1.335 added an `Interrupt` hook: "Runs when an interrupt ends Claude's turn in
the main conversation, such as when you press `Esc`" (code.claude.com/docs/en/hooks, section
Interrupt). It does not run while Claude Code is exiting, nor when queued messages are sent with
`Ctrl+Enter` (that turn goes on). OpenTelemetry was looked at for the same signal and has none:
no turn-end, interrupt or session-end event, and its log batches leave every
`OTEL_LOGS_EXPORT_INTERVAL` (5 s by default), where a hook line is read at the next 200 ms tick.

## Decision
`setup` installs ccworld's hook for `Interrupt` too, listed apart from the required events
(`LATER_EVENTS`): the installed check does not ask for it, so an install made before it, or a
Claude Code too old to fire it, still counts as installed and keeps the idle fallback. An
`Interrupt` line of the main agent anchors a `Working` or `Blocked` session at the line's time,
after closing the main agent's open prompts. It changes nothing when the session already rests,
erred or hit a plan limit, when a turn or main-agent work began after it (a line that landed a
poll late), or while a subagent's prompt is open. Main-agent prompt lines older than it are
taken as answered.

## Alternatives
- Lower `IDLE_FALLBACK_MS`: the wait leaves room for a `Stop` line that lands after the idle
  status (how long that gap can be is not measured), and the rest would still wait for the
  session file's next read.
- Telemetry (`api_request` with `request_status` `cancelled`): batched, often seconds late, and
  only present when a collector runs and the session was started with telemetry on.
- Require `Interrupt` in the installed check: every install made before this would show the
  "no hooks in this session" hint until `setup` runs again, a visible change for no gain.

## Consequences
Once the user runs `ccworld setup` again, an interrupted turn rests within one tick of the hook
line instead of after 5 to 6 s; the state reached is the one the fallback reached. Without the
hook nothing changes. A Claude Code older than 2.1.335 that rejects an unknown hook name in its
settings would be a reason to install the event only for newer versions.
