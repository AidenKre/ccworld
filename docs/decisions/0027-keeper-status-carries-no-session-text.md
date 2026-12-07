# 0027. `ccworld status --json` gives the keeper facts about sessions and none of their text

Date: 2026-12-07
Status: accepted

## Context

The keeper needs to know which sessions exist and what each is doing. It reads that status as
trusted context, so any text a session can influence would sit there looking like ccworld's own
word. A hook's `additionalContext` is cut at about 10,000 characters (0025), and a session with
only messaging tools cannot read the part that was cut off.

## Decision

`ccworld status --json` gives, for each session, these fields and no others:

- the session id;
- the name Claude Code lists for it;
- the basename of its folder, not the path;
- its state, one of `working`, `waiting`, `idle`, `unknown`;
- the seconds since the last change.

No session text is allowed: no titles, no questions, no transcript lines. The rendered status
is at most 8,000 characters.

## Alternatives

- **Include titles or the question a session is waiting on.** Richer briefings, but it hands
  whatever wrote that text a place in the keeper's trusted context.
- **Let the keeper read transcripts.** The same exposure, much larger, and it needs file tools.
- **A ceiling at the 10,000 cut.** No margin, and the cut was only found approximately.

## Consequences

A briefing can say who is waiting but not what for; the owner opens that session to find out.
The name is free text all the same. It is kept because a message is addressed by it and the
keeper already sees it in its session list; the approval prompt is the defence (0025). Anything
rendering the status has to stay under the ceiling however many sessions there are and however
long their names. Revisit if the keeper cannot do its job without more, in which case a new
field must be one a session cannot write freely.
