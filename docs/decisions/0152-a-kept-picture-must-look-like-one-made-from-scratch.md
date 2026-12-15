# 0152. What is kept between frames must look like a compose from scratch

Date: 2026-12-14
Status: accepted

## Context

The composer, the scene, the encoder and the terminal adapter keep more and more from one frame
to the next so as not to work it out again. A mistake in any of them leaves stale cells on
screen, and a test of one against another that shares the same shortcut does not see it.

## Decision

`ui/compose/tests/same_screen` drives the composer and the real adapter through the states the
app goes through, and after every frame that arrives compares the screen with a compose by a
composer that holds only history: what the next picture depends on. `forget` there and
`Scene::cold` name that history, and a field of the composer or the scene that they do not name
starts anew. New history that is not named fails only the stories that reach it, so it comes
with a story that does.

A cache deeper than that is shared with the compose from scratch, and both show the same stale
cells, unless it has a hook for tests. `Harbour::cool` drops the sea grid and works the fishing
slots out again, and `unremembered` turns off the process-wide memory of dory plans. A new
cache in the harbour or in a static comes with such a hook and a story that reaches it.

Two screens are the same when every cell looks the same: a space or an octant glyph by the
colours of its 8 pixels, so that a glyph and its complement with the colours exchanged are
equal; any other char by the char, its style and the cell it was written at.

## Alternatives

- Compare the composer's frames cell by cell: the encoder may draw the same pixels either way
  round, depending on what it drew before.
- Compare with a second composer that keeps its caches: it would share the mistake.
- A terminal of its own in the test: it would not cover the adapter's memory of the screen or
  its repair after a failed write.

## Consequences

`ccworld-term` offers `testutil::StandIn`, the adapter on a `Screen`, because only that crate
may speak the terminal's protocol. The harness drives the composer as `app/run` does rather
than the app itself, so a change there to when a snow frame is taken is to be made in the
harness too. The stories run in windows of 30,000 cells, where a scene takes blocks back.
