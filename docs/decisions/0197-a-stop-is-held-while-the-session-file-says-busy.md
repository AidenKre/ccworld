# 0197. A `Stop` is held while the session file says busy

Date: 2026-12-24
Status: accepted

## Context
ccworld showed `Done` when the `Stop` line arrived. The person's own `Stop` hooks run beside
ccworld's (Claude Code runs an event's hooks in parallel), can take minutes, and can send the
agent straight back to work. Measured with Claude Code 2.1.356, one session with a `Stop` hook
that slept 6 s: its session file said `busy`, with `statusUpdatedAt` before the `Stop`, for the
whole time the hook ran. In two interactive sessions with a 4 s hook the file left `busy` 10 to
20 ms after the hook ended: for `idle`, or for `shell` in the one that had a background command
running. When that command ended, the session began a new turn by itself.

## Decision
A `Stop` without background work, read while the session file says `busy` with a change time not
after it, is held: the session stays `Working` and becomes `Done`, dated at the `Stop`, once the
file says anything but `busy`, once an `idle_prompt` notice arrives, or after 600 s. In every
other case it is `Done` at once. Anything that would take a `Done` back to work drops the held
`Stop`, as do a reply in the transcript and a `busy` or `waiting` status changed after the `Stop`.

600 s is Claude Code's default timeout for a command hook (code.claude.com/docs/en/hooks,
Timeouts): a hook left at the default has been cancelled by then, and a file that still says
`busy` is one that will not say otherwise.

## Alternatives
- A fixed delay: any length is both too long for a session without hooks and too short for one
  that runs its tests.
- A shorter cap: a `Stop` hook that runs a test suite takes minutes.
- `stop_hook_active`: it marks the `Stop` after a blocked one, never the one that will be blocked.
- The transcript's `system` lines: they are written after the hooks have run, but their shape is
  undocumented and the file already says the same.

## Consequences
`Done` waits for the file, which is read once a second, so it comes up to about a second later.
A session whose file never leaves `busy` reads `Working` for ten minutes, and one with a `Stop`
hook configured to run longer reads `Done` while it still runs.
