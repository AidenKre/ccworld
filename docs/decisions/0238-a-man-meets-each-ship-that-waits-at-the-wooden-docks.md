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
- He is drawn by hand like the owls, nine pixels tall as they are nine wide: a bearded man in a
  yellow oilskin coat and sou'wester with a lantern, in the owls' half-transparent slate edge.
  At seven or eight his face and beard are lost, at ten or eleven he crowds the lighthouse.
  His lantern lights his coat and, faintly, what is within two pixels of it.
- His walk from the side has eight pictures, a step with each leg. A boot that is down moves
  back a pixel in the picture as he goes one ahead, so it stays where it was set. He is seen
  from in front as he comes out of the door and from behind where a way climbs.
- Four fixed ways lead from the lighthouse's door over the snow. They are counted in picture
  pixels from its foot, and hold in every window because the composer's views differ only in
  the sea round the island. A man, and a fire, is painted without the pixels that a pine or a
  house nearer than he is covers. Tests hold every step against the land, the houses and the
  trees.
- The places of one wharf are 14 and 12 pixels apart with the fire between them, so its two men
  and their fire are told apart. The man of the farther place stands up to 20 pixels from the
  wharf: nearer the water the brackets of a selected ship take the cells, or a house stands.
- While he waits he stands with his lantern towards the ship. Once in half a minute he stamps
  his feet, looks round or lifts the lantern, for two seconds at most. By the fire he puts the
  lantern away, turns to the fire and holds out his hands, and rubs them or stamps as rarely.
  No two men move at the same time.
- He leaves once the ship lies at its berth and the door is free, a pixel every 400 ms, and
  turns round where he is when it is answered or gone. The fire is lit after ten minutes and burns until that ship is
  answered, also when the wall clock steps back.
- One man at a time is at the door, whichever wharf he belongs to: the first fourteen steps
  of the ways lie so close that two there would be painted over each other. So of four called
  at once the last leaves sixteen seconds after the first. A man coming home stands fourteen
  steps off until the door is free, and keeps as far behind another of his wharf. Nobody
  comes out while one of his wharf is on his way home. Farther out a man still passes before
  another of his wharf who stands at his place or comes the other way.
- Drawn for the first time, or after a time out of sight, he stands as far along his way as
  the ship has waited, with no walk and no footprints. If two would then be at the door, the
  second is still inside.
- Footprints are pressed into the scene's snow, in four strengths over two minutes: a boot's two
  pixels where each boot comes down, two pixels of snow between them, the far foot's a row up.
  He sets his boots on the same prints going home. They are a clear blue: among the pines on the
  crest, single dark pixels cannot be told from needles.
- Labels, brackets, bars and boxes win over him cell by cell, and every ship lies over him.
- A terminal that shows no pictures shows neither a man nor his footprints.

## Alternatives

- **A search for a way at run time.** The land is the same in every window, so four written
  ways that tests check do the same with nothing to compute.
- **Prints with no snow between them.** They are seen from farther off, but as a blue stream.
- **Painting him into the scene.** Every step would rewrite cells of the frame.
- **A path trodden deeper by each wait of the day.** The logbook is only written while ccworld
  runs; the count would need a read of the file.

## Consequences

A change to the island's coast, houses or pines, to the wharves or to where labels go can put a
way or a standing place in the wrong spot; the tests in `world::wharfman::way` and
`ui::compose::wharfmen` say so. A man behind a pine is a new picture at that step. A man who
stands is laid out anew only when he moves, and the few small pictures of a movement are sent
again each time, because the terminal's adapter forgets a picture that is not shown for sixty
frames. The fire's four pictures are sent once while they keep being shown.
