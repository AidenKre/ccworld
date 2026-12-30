# 0237. Sessions that edited one file trail nets with the same corks

Date: 2026-12-30
Status: accepted

## Context

When two live sessions edited one file within 30 minutes, the panel of each names the other
(0184). That is seen only with one of them selected. The two ships lie anywhere: in different
quadrants at sea (0084, 0177), at a wharf or at the gray dock, where three pixels of water lie
between a hull and the bow behind it.

## Decision

- Each ship trails a torn scrap of net with three cork floats at its stern, 10 x 6 picture pixels.
  Ships that belong together have corks of one colour.
- A ship trails a net exactly while its panel names a clash, both the strong kind (one file)
  and the weak one (two worktrees), and it looks the same for both. The panel says which it is.
- A ship has one net. Sessions joined by a chain of clashes are one tangle and share one
  colour, so a ship that clashes with two others matches both. Every clash that holds joins, also
  one no panel names.
- The model numbers the tangles when it works the clashes out. A tangle keeps its number while
  it holds and a new one takes the lowest free number. When two join, the lower number stays;
  when one parts, one side keeps it. A net's colour changes at no other time.
- Numbers 0 to 3 have a dye each. Every net past them has undyed, pale cork, and keeps it until
  its clash is over even if a dye comes free. Sessions past the cap of ships count too.
- The net is part of the hull's picture (0183), so it rides with the ship, and labels and the
  selection's corners take their cells from it. It lies behind the hull, over its ice, inside
  the room dories keep clear of. Its corks reach three pixels past the hull and only its twine
  reaches five, low on the water. The corner of the selection hides the middle cork; the one
  above it and the one under the hull still show whose net it is.
- It comes and goes in one frame, sends no notification and gives no place in the Tab order.

## Alternatives

- **A net from ship to ship.** It would cross the island and the labels.
- **A colour for each pair.** A ship in two clashes would need two scraps, and a dock berth has
  room for one.
- **Joining only by the clashes named.** The one named is the other sessions' newest edit, so
  with four sessions or more an ordinary edit could join or part tangles and change colours,
  and leave one pair with two colours, while every clash held.
- **A paler or smaller scrap for the weak kind.** At this size it reads as another colour or as
  a scrap half hidden.
- **More dyes, or using one twice.** A fifth is too near a flag, a flame, the selection or
  another dye, and two pairs with one dye would say something false.
- **A net only while the other ship is in the picture.** The clash is as real when it is not.

## Consequences

With more than four tangles at once, plain corks say only that there is a clash. Two ships of one
colour in a tangle of three may not have edited the same file; the panel names the one that did.
The hull's picture is made again when a clash begins, ends or changes its number, and at no
other time. A new thing drawn at a stern has to share the room.
