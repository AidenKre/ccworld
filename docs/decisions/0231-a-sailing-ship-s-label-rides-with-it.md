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
- Labels of sailing ships are drawn beneath those of moored ships, and among themselves those
  that give a state are drawn over those that do not. The selected ship's label is on top.
- A sailing label limits no other name's run into free cells, and its own name is not cut.
- The slot's width, and so the wrap onto one line or two, is that of the berth bound for from
  the moment the ship is given it.

## Alternatives

- **Keep the label at the berth.** Withdrawn by the owner.
- **One rule for the left edge of every ship.** It would have moved the labels of moored ships.

## Consequences

- While a ship passes beneath a moored label, part of its name or state is hidden.
- While it sails, its text may read on from, or under, another label's.
