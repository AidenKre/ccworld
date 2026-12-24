# 0200. A selected ship the cap hides takes a drawn ship's place, and Tab walks them all

Date: 2026-12-24
Status: accepted; amends 0018

## Context
Past twelve ships the rest are counted as `+N hidden` (0018). Tab reached only those that need
the person, and one of those that was hidden could be named in the panel and not seen: a hidden
idle session could not be chosen at all.

## Decision
Tab and Shift-Tab walk those that need the person, as before, and then the other hidden ships in
the order of the fleet. `n` goes only to those that need the person. While a hidden ship is
selected it is drawn, and the first to give up its place among the drawn ships of its zone
(else of all) stands down, so the count of ships drawn and of `+N hidden` stay the same. Both
change places at once, with no voyage, and back again when the selection moves on.

## Alternatives
- **Draw a thirteenth ship.** The cap is the owner's and a full zone has no thirteenth berth.
- **Let them sail in and off.** Every Tab past hidden ships would put two ships under way for
  seconds, and a quick walk would fill the sea with them.
- **Take the least important ship of the whole map.** Calm only when it lies in the same zone;
  otherwise two berths change, and a full pier would leave the chosen ship without one.
- **Show it in the panel only.** It was already so, and the eye looks at the map.

## Consequences
The ship that stands down can matter more than one of another zone that stays: a working ship
for a working one while anchored ships stay. A ship that is renamed while hidden is drawn, as it
is selected.
