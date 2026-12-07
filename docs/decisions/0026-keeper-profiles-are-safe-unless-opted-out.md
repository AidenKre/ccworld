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

The safety settings, above all the ask rule on `SendMessage` and the hook that honours "don't
ask again" (0025), apply to every profile, the user's own included, unless that profile turns
safety off. The opt-out is per profile.

## Alternatives

- **Safety always, with no opt-out.** A user's own agent may need a launch that the settings
  get in the way of, and it is their machine.
- **Safety only for the built-in profile.** A custom profile would send without asking, and
  nothing on screen would say that the gate was gone.

## Consequences

A new profile is gated without the user doing anything. Turning safety off is a deliberate act
with a real cost: ccworld's approval no longer stands between that keeper and other sessions,
including between it and instructions hidden in a session name (0025). Extra arguments reach
the same command line as the safety flags, so whatever builds that line has to see that they
cannot switch safety off by accident. Revisit if Claude Code prompts for SendMessage without
a rule, or offers its own per-launch gate.
