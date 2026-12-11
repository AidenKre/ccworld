# 0086. `L` selects the lighthouse and `o` is left free

Date: 2026-12-10
Status: accepted
Superseded in part by 0095: a walk key from the lighthouse goes to the ship that way, not back to the ship that was selected.

## Context

Record 0064 took the lighthouse off the walk and made `o` the key that selects it, with `L`
doing nothing. The owner is used to `L` then Enter to reach the keeper, and wants `o` kept free
for a later use (issue 283).

## Decision

- `L` (Shift-l) selects the lighthouse and opens nothing. `L` again, while it is selected,
  selects the ship that was selected before. This replaces the key of 0064.
- `o` does nothing in the harbour: no change of selection, no keeper, no message. It is not
  given a new use here.
- Kept from 0064 unchanged: `h j k l` and the arrow keys never end on the lighthouse, and
  lowercase `l` still moves right. A walk key pressed while the lighthouse is selected only
  goes back to the ship that was selected (or the first ship, if that one is gone). Enter on
  the lighthouse opens the keeper; `Tab` keeps its stop there while the keeper needs
  attention (0043); a mouse click on it is unchanged.
- The key hint on the bottom border reads `L lighthouse`, and the README, the gallery entry
  for the lighthouse and every text that named `o` for it name `L`.

## Alternatives

- **Keep `o` and add `L` as a second key.** Two keys for one thing, the hint would name both,
  and `o` would not be free.
- **Keep `o`.** The owner asked for `L` and for `o` to be free.

## Consequences

- Opening the keeper is `L` then Enter. A held `L` alternates between the lighthouse and the
  ship and opens nothing.
- The hint line keeps its width (`o` and `L` are one cell each), so only the one glyph changes
  in any picture that shows it.
- End-to-end tests of the keeper press `L`, then Enter; tests check that `o` changes nothing.
