# 0027. `ccworld status --json` gives the keeper facts about sessions and none of their text

Date: 2026-12-07
Status: accepted

## Context

The keeper needs to know which sessions exist and what each is doing. It reads that status as
trusted context, so any text a session can influence would sit there looking like ccworld's own
word. A hook's `additionalContext` is cut at about 10,000 characters (0025), and a session with
only messaging tools cannot read the part that was cut off.

## Decision

`ccworld status --json` prints this shape, with no other fields:

```json
{"sessions":[{"id":"","name":"","folder":"","state":"idle","since_s":0}],"truncated":false}
```

- `id`: the session id;
- `name`: the name Claude Code lists for it;
- `folder`: the basename of its folder, not the path;
- `state`: one of `working`, `waiting`, `idle`, `unknown`;
- `since_s`: the seconds since the last change;
- `truncated`: always present, true when any session was left out.

No session text is allowed: no titles, no questions, no transcript lines. The rendered status
is at most 8,000 characters. To fit, drop the `idle` sessions that changed longest ago first;
if only others remain and it is still over, drop those that changed longest ago.

## Alternatives

- **Include titles or the question a session is waiting on.** Richer briefings, but it hands
  whatever wrote that text a place in the keeper's trusted context.
- **Let the keeper read transcripts.** The same exposure, much larger, and it needs file tools.
- **A ceiling at the 10,000 cut.** No margin, and the cut was only found approximately.

## Consequences

A briefing can say who is waiting but not what for; the owner opens that session to find out.
The name is free text all the same. It is kept because a message is addressed by it and the
keeper already sees it in its session list; the approval prompt is the defence (0025). With many
sessions or long names some are missing, and `truncated` is the only sign of it. Revisit if the
keeper cannot do its job without more, in which case a new field must be one a session cannot
write freely.
