# 0231. A sailing ship's label rides with it, under the labels of moored ships

Date: 2026-12-26
Status: accepted

## Context

A sailing ship's label hung at the berth it was bound for (one consequence of 0096), so that
it never rode over another label. On screen the name and state jumped to the destination while
the ship was still on its way, and the owner withdrew the rule.

## Decision

- The label hangs under the ship and moves with it every tick. The two rules for its left edge
  (the slot's, or the sprite's edge) are mixed by the share of the voyage done, from the rule
  left to the rule of the berth (`ui::ships::Hang`), so neither end jumps.
- Labels are drawn in this order, the last on top: sailing ships that give no state (the
  selected one last of them), sailing ships that give one, sailing ships that wait for the
  person, moored ships (the selected one last of them), and the selected label of a sailing
  ship if it gives a state. A selected sailing ship with no state passes beneath others: the
  panel names it and the brackets show it.
- A sailing label limits no other name's run into free cells, and its own name is not cut.
- The slot's width, and so the wrap onto one line or two, is that of the berth bound for from
  the moment the ship is given it.

The owner chose on 2026-12-26 that moored labels stay on top and that the hunt's rule 3 may
be relaxed only while a ship is sailing: "you can relax that test only when a ship is
sailing. But when you run the test for the clutterness, no ship should be sailing". So the
state word is not required of a session while its own ship is under way, as the app reports it
(`App::sailing`); a wrong word is still refused, a moored ship's word is still required while
others sail past, and the crowd test must judge more than 90 ticks with no ship under way.

## Alternatives

- **Keep the label at the berth.** Withdrawn by the owner.
- **One rule for the left edge of every ship.** It would have moved the labels of moored ships.

## Consequences

- While a ship passes beneath a moored label, part of its name or state is hidden.
- While it sails, its text may read on from, or under, another label's.
