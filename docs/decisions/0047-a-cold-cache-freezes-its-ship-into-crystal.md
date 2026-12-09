# 0047. A cold prompt cache freezes its ship into crystal, timed from the transcript

Date: 2026-12-08
Status: accepted

## Context

A message sent after a session's prompt cache has expired re-reads the whole conversation at
full price. The owner wants to see from across the room which sessions are about to go cold
and which already have. Claude Code does not report the cache's expiry; its transcript has the
time of every line and, per reply, `usage.cache_creation` with `ephemeral_1h_input_tokens` and
`ephemeral_5m_input_tokens`.

## Decision

- **Clock.** The cache's life counts from the last request of the session's own thread: the
  time of the main-thread `user` line it answered (the prompt or tool result), or of the reply
  itself when no such line came after the reply before. Subagent requests, in their own files
  or inline as `isSidechain`, are not counted: they keep only their own cache warm. A
  main-thread `user` line newer than the last reply restarts the clock at once: its request
  refreshes the cache, so a ship just prompted thaws, even if the request fails. Any state
  counts, since an idle, blocked or subagent-waiting session goes cold just the same.
- **Lifetime.** One hour when the last reply that wrote to the cache wrote one-hour tokens,
  five minutes when it wrote five-minute tokens; one that wrote both is read by the kind it
  wrote more of, the hour on a tie. A reply that writes nothing keeps the last known one. No lifetime is assumed: without the breakdown nothing is shown.
- **Freeze.** The last ten minutes of the life, or its last half if shorter, raise
  `ShipFx::cold` from 0 to 256; it stays at 256 after expiry. Only conversations whose last
  main request sent 50,000 tokens or more (input, cache write and cache read) freeze. A
  compaction replaces that count with its `postTokens`, which is what the next message reads.
  `/clear` starts a new transcript, so it starts with no clock.
- **Look.** A faceted crystal block grown from the waterline, a point over each mast, drawn
  over the ship and under its flag, fire and lantern light, so urgent states still read. It is
  cyan with a pointed top, unlike snow, floes and the grey plan-limit frost. A fully cold ship
  stops bobbing.
- **Words.** `cold in 8m` / `cold 158k` in place of the label's figure, and a sentence in the
  panel, except for blocked, errored and limited sessions, whose words keep priority.

## Alternatives

- **Timing from the reply line.** Simpler, but a reply can be written minutes after its
  request, and the cache counts from the request.
- **Counting subagent requests.** They share no cache with the parent, so the parent would
  look warm while going cold.
- **Assuming one hour when the breakdown is missing.** Wrong for five-minute caches, and the
  owner asked for nothing rather than a guess.

## Consequences

The countdown can be off by the gap between the transcript's timestamps and the API's own
clock, a few minutes at most; the README says so. If Claude Code renames the breakdown fields,
ships simply stop freezing. The crystal's outline is made once per ship sprite and kept with
it, as the frost is; only the tint is painted per frame. `bench/tests.rs` holds 12 cold ships
to the byte and changed-cell budgets.
