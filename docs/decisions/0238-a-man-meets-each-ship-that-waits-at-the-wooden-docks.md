# 0238. A man with a lantern meets each ship that waits at the wooden docks

Date: 2026-12-30
Status: accepted

## Context

A ship that waits for the person lies at the wooden docks. A small figure from the lighthouse is
to walk out to it, light a fire when the wait is long, and go home when it is answered. He
means that somebody waits, so he must never be out for another reason, and he must not hide a
label, the selection brackets or the ship.

## Decision

- `world::wharfman` walks the men and paints them as pictures over the cells, as the owls are
  (record 0221). `ui::compose` tells it which berths of the wooden docks hold a blocked ship.
  There are four such berths, so at most four men. A blocked ship offshore gets none.
- Four fixed ways lead from the lighthouse's door over the snow. They are counted in picture
  pixels from its foot, and hold in every window because the composer's views differ only in
  the sea round the island. A man is painted without the pixels that a pine or a house nearer
  than he is covers. Tests hold every step against the land, the houses and the trees.
- He leaves once the ship lies at its berth, a pixel every 400 ms, and turns round where he is
  when it is answered or gone. The fire is lit after ten minutes and burns until that ship is
  answered, also when the wall clock steps back.
- Drawn for the first time, or after a time out of sight, he stands as far along his way as
  the ship has waited, with no walk and no footprints.
- Footprints are pressed into the scene's snow, in four strengths over two minutes. They are a
  broken line, two pixels of print and two of snow, in a clear blue: among the pines on the
  crest, single dark pixels cannot be told from needles.
- Labels, brackets, bars and boxes win over him cell by cell, and every ship lies over him.
- A terminal that shows no pictures shows neither a man nor his footprints.

## Alternatives

- **A search for a way at run time.** The land is the same in every window, so four written
  ways that tests check do the same with nothing to compute.
- **Painting him into the scene.** Every step would rewrite cells of the frame.
- **A path trodden deeper by each wait of the day.** The logbook is only written while ccworld
  runs; the count would need a read of the file.

## Consequences

A change to the island's coast, houses or pines, to the wharves or to where labels go can put a
way or a standing place in the wrong spot; the tests in `world::wharfman::way` and
`ui::compose::wharfmen` say so. A man behind a pine is a new picture at that step. Standing men
cost nothing, and the fire's three pictures are sent once while they keep being shown.
