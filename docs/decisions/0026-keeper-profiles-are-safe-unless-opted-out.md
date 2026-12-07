# 0026. The keeper's launch is a profile, with safety on unless that profile opts out

Date: 2026-12-07
Status: accepted

## Context

The lighthouse should be able to open an agent of the user's own, not only the built-in
keeper. Without a `permissions.ask` rule on `SendMessage`, SendMessage never prompts in
default mode (0025), so a launch that carries none of ccworld's settings may send to other
sessions with nobody asked.

## Decision

The keeper's launch is a user-configurable profile with these fields:

- directory: where the session is started;
- model;
- name: the session's name;
- extra arguments: passed to `claude` as well;
- safety: on or off, defaulting to on.

Safety on, the default for every profile, the user's own included, means all of:

- `--setting-sources ""`;
- `--tools SendMessage,ListAgents`, plus `Read,Edit` only for a notes file;
- `--strict-mcp-config`;
- `--permission-mode default`;
- the ask rule on `SendMessage` and the approval hook that honours "don't ask again" (0025).

While safety is on, extra arguments that would undo it are rejected, also in `--flag=value`
form: `--settings`, `--setting-sources`, `--tools`, `--allowedTools`, `--allowed-tools`,
`--permission-mode`, `--dangerously-skip-permissions`, `--allow-dangerously-skip-permissions`,
`--mcp-config`.

Safety off, chosen per profile, removes all of the above, so a user's own agent runs with its
own tools and settings. ccworld then passes only the name, the model, the user's extra
arguments and a `--settings` holding the status and send-record hooks.

## Alternatives

- **Safety always, with no opt-out.** A user's own agent needs its own tools and settings, and
  it is their machine.
- **Safety only for the built-in profile.** A custom profile would send without asking, and
  nothing on screen would say that the gate was gone.

## Consequences

A new profile is gated without the user doing anything. Turning safety off is a deliberate act
with a real cost: ccworld's approval no longer stands between that keeper and other sessions,
including between it and instructions hidden in a session name (0025). The rejected arguments
are a list, so a new Claude Code flag that loosens permissions or adds tools has to be added to
it. Revisit if Claude Code prompts for SendMessage without a rule, or offers its own per-launch
gate.
