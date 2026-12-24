# 0198. A turn ended with background work running is a state of its own

Date: 2026-12-24
Status: accepted

## Context
A `Stop` with `background_tasks` left the session plain `Working`, so a ship whose turn was over
looked busy. With only a shell or a server left, the session then went quietly to rest once its
file said `idle`, or read `working` for good while the file said `shell`: the person was never
told it had finished. Claude Code's `Stop` input lists each task with a `type` (`shell`,
`subagent`, `monitor`, `workflow`, `teammate`, `cloud session`, `MCP task`, or an internal name;
code.claude.com/docs/en/hooks, Stop input). With background agents running the session file was
measured to stay `busy`, its `statusUpdatedAt` unchanged, across several ended turns.

## Decision
The state is `Background`: the ship lies at its fishing place with sails furled and no wake.
Tasks of type `subagent`, `teammate`, `workflow` and `cloud session` are agents, as is one with
no type; every other is a task. The hook line carries the number of tasks that are not agents as
`bgj` beside `bg`.

- While agents run the session goes on by itself: it does not ask for the person, and counts as
  working in the logbook, `status --json` and the profile.
- With only tasks left it has finished: it counts as needing the person, Tab stops on it, its
  lantern is lit, and a visit marks it seen. The panel still says what runs.

It ends when the main agent works: its prompt, tool result, question or compaction, a reply in
the transcript, or a `busy` or `waiting` status changed after the turn's end. A background
agent's own events do not end it. Agents that leave the file `idle` for 5 s after the end are
taken as gone.

## Alternatives
- Keep it `Working` and only furl the sails: the two cases differ in what they ask of the person,
  which every list of states needs to know.
- Lower the agent count on each `SubagentStop`: the session wakes when an agent finishes and its
  next `Stop` names what is left.

## Consequences
Nothing says when a shell or server ends without waking the session, so the panel may name it
until the next event. A turn with only tasks left is not held while the file says `busy`
(decision 0197): what the file says with a shell running is not measured. A line written by an
older hook has no `bgj` and counts every task as an agent.
