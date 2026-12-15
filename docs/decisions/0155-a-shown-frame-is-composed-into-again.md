# 0155. The frame shown last is composed into again

Date: 2026-12-14
Status: accepted

## Context

Every compose built a blank frame and the encoder wrote every cell of the window into it,
although at a tick most cells draw what they drew before. While the snow is fast the app
holds the last frame anyway, for the snow frames.

## Decision

`Composer::compose_snowed_into` draws into that frame, and the encoder writes only the
blocks in which a cell draws differently and those that held text. So a held frame is, at
every cell, what the encoder last gave it, except under the text of the last whole compose.

## Alternatives

- Fill the held frame blank and write all of it: saves the allocation, not the writes.
- Have the encoder keep a copy of its cells to compare with: more memory, and it could say
  nothing of a frame someone else wrote to.

## Consequences

Whoever writes into a frame the composer made must either add its cells to what is written
again at the next compose, or not hand that frame back: the app keeps no frame with a box on
it. A new thing laid over the encoder's cells inside the composer goes with the text. A frame
of another size, or with a cell kept out of its word, is not composed into, so a wide or far
char on screen (most CJK, emoji) costs a whole frame. The same-screen harness (0152) composes
into its shown frame as the app does, and compares with a compose into a blank one.
