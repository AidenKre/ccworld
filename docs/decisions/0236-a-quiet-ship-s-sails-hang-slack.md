# 0236. A quiet ship's sails hang slack

Date: 2026-12-30
Status: accepted

## Context

A working session with no sign of life for ten minutes says `quiet 18m` in its label and panel.
Its ship looked like any ship under way, so it was found only by reading labels. Long builds and
long thinking are normal, so the picture may inform and must not raise an alarm.

## Decision

- While a session is quiet its ship's sails are set but slack (`Sails::Slack`), and it makes no
  wake and no foam. The state stays `Working`: the place, the Tab order, the notifications and
  the count of ships that need the person do not change.
- `Session::quiet_ms` is the only rule. The label asks it for its words and `ui::ships::slacken`
  for the look, with the same clock in the same frame.
- The look is put on after the ships have been moved along their voyages. A ship that turns
  quiet under way goes on along its route with slack sails and no wake; one whose session ends
  while quiet sails off under full sail, as a session that has ended is not quiet.
- Slack canvas is grey, hangs in folds and narrows downwards, where a full sail is light and
  widens to its foot. On a mast too short for a fold to show in each sail, as in every window
  today, it hangs as one cloth over the yards; sail by sail it could not be told from furled.
- In ice, as its prompt cache goes cold, a quiet ship keeps its slack sails.

## Alternatives

- **A state of its own beside `Working`.** Every list of states would have to answer for it, and
  it would need events of its own to begin and end, a second copy of the rule.
- **Furled or half sails.** They mean at rest, and blocked or failed.
- **Sails that go slack by degrees.** The label turns in one frame, and a ship between the two
  looks would say neither.
- **A dimmed ship or a light.** Dim is lost at night, and a light asks for the person.

## Consequences

The sprite is built again only when a ship turns quiet or shows life, as for any change of look.
A new rig has to draw slack sails too. A ship that sails in when ccworld starts, its session
already quiet, does so without a wake.
