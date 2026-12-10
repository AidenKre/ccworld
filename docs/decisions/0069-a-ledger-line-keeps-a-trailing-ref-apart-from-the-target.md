# 0069. A ledger line keeps a trailing ` [ref]` apart from the target

Date: 2026-12-10
Status: accepted

## Context

The keeper's ledger (0032) keeps the `to` of each send as its `target`. Claude Code also takes
`name [ref]` to pick one of several sessions of one name (0037, case 1), and a keeper was seen
writing that form to a session whose name no other session had (0037, #188). A reader that
compares `target` with a session's name would find no session for such a line. Nothing reads
the ledger yet. A session's name may itself end in square brackets, and the two cannot be told
apart from the text alone.

## Decision

`ccworld keeper-hook sent` splits a trailing ` [ref]` off `to`: a space, `[`, a ref of 1 to 128
bytes of `A-Z a-z 0-9 _ -` (`is_token`), and `]` at the very end, with a name of more than
spaces before it. Only the last such part is split. The name is the `target`, and the ref goes
in a `"ref"` key after it, a key this record adds to the ledger line described by record 0032;
a line with no ref has no `"ref"` key, so lines written before this record still read the same.
Any other `to` is all target: `name [two words]`, `name[r7]`, `name []` and ` [r7]` are kept
whole. So is a `to` whose name cleans to nothing, such as a zero-width space before ` [r7]`:
splitting it would leave no target, and the send would not be recorded at all. Spaces left at
the end of the target, as in `name  [r7]`, are trimmed.

A session whose own name ends in a space and a bracketed token, such as `skiff [r7]`, is
recorded as target `skiff` with ref `r7`. That is accepted: such names are rare, telling them
apart would need the session list, and the line still holds every character of `to`, so a
reader can join the two again.

## Alternatives

- **Drop the ref.** Smaller, but with two sessions of one name the line would no longer say
  which was meant, and that is the case the form exists for.
- **Split only when no session has the whole text as its name.** The hook would have to read
  the session list on every send, and the answer would change as sessions come and go.
- **Split any trailing bracketed part.** `name [two words]` is more likely a name than a ref.
- **Always write `"ref"`, null without one.** Every line would grow, for a key most sends lack.

## Consequences

A reader can compare `target` with session names directly, and resolve `ref` when it needs to
(resolving it is not done here). A reader must treat a missing `"ref"` as none. The shape of a
ref is assumed from what was seen, not documented; if Claude Code's refs hold other characters,
such sends keep the whole form as the target and this record is revisited.
