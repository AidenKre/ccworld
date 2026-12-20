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
`Ctrl+Enter` (that turn goes on). It runs synchronously: Claude Code ignores `async` on it. An
older Claude Code does not know the name: it shows a "Settings Warning" dialog at every start,
and below 2.1.101 it ignores the whole `settings.json`.

OpenTelemetry was looked at for the same signal and has none: no turn-end, interrupt or
session-end event, and its log batches leave every `OTEL_LOGS_EXPORT_INTERVAL` (5 s by
default), where a hook line is read at the next 200 ms tick.

## Decision
`setup` installs ccworld's hook for `Interrupt` only when `claude --version`, asked of the
`claude` on `PATH`, says 2.1.335 or later. When it says less, or nothing that can be read, the
hook is left out, one ccworld added before is taken out, and setup says so. The event is listed
apart from the required ones (`LATER_EVENTS`): the installed check does not ask for it. Its
entry has no `async` key.

An `Interrupt` line of the main agent anchors a `Working` or `Blocked` session at the line's time,
after closing the main agent's open prompts. It changes nothing when the session already rests,
erred or hit a plan limit, when a turn or main-agent work began after it (a line that landed a poll late),
or while a subagent's prompt is open. Work and prompt lines stamped within 60 s before it that land later do
not put the session back to work; an older stamp is taken as later work, so a wall clock that stepped back cannot hide the session.

It is left to the idle fallback, as if the hook did not exist, in two cases:

- a subagent is tracked as running: `Esc` does not stop a background agent;
- a prompt is stamped within 500 ms before it: with queued messages, `Esc` can stamp the next
  prompt's line at or just before the interrupt's. Such a prompt that lands late still counts.

An `Interrupt` line never counts as the newest event the idle fallback compares with the session
file, so one that changes nothing, or is overtaken, does not hold the fallback off.

## Alternatives
- Lower `IDLE_FALLBACK_MS`: the wait leaves room for a `Stop` line that lands after the idle
  status (how long that gap can be is not measured), and the rest would still wait for the
  session file's next read.
- Telemetry (`api_request` with `request_status` `cancelled`): batched, often seconds late, and
  only present when a collector runs and the session was started with telemetry on.
- Require `Interrupt` in the installed check: every install made before this would show the
  "no hooks in this session" hint until `setup` runs again, a visible change for no gain.
- Read the version from a session file, which names the Claude Code that wrote it: there may be
  none at setup, and it can be an older process than the installed one.

## Consequences
Once the user runs `ccworld setup` again, an interrupted turn rests within one tick of the hook
line instead of after 5 to 6 s; the state reached is the one the fallback reached. Without the
hook nothing changes. Setup now runs `claude --version` once per install. It judges the `claude`
on `PATH` only: another, older Claude Code reading the same `settings.json`, or a downgrade after
setup, would show the warning until setup runs again. A foreground subagent stopped by `Esc` that
never reports its end keeps the hook without effect until the next finished turn.
