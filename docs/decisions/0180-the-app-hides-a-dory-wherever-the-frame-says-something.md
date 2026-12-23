# 0180. The app hides a dory wherever the frame says something

Date: 2026-12-22
Status: accepted

## Context

A dory drawn into the cells costs a repaint of the cells under it at every step. Kitty can
show it as a picture placed over the cells instead (see the record on dories and owls as kitty
images). A picture lies over text, so something must decide which dories may be shown, and the
terminal keeps pictures that the frame knows nothing of.

## Decision

- The world gives a list of dories (place, size, way it faces) and paints none. `ui::compose`
  makes the list of sprites; `ccworld_term::graphics::Layer` alone knows what is uploaded and
  placed. Owls are to join by adding to that list.
- The composer, not the adapter, decides what covers a sprite, by the whole cell: a dory is
  left out while its picture's box touches a cell that holds text (label, panel, the cells
  the selection marker keeps free), a bar row, the settings box or the token table. It is
  left out whole, never cropped.
- Everything else of the picture lies under a dory: sea, ships, the spotlight, a catch, a
  wake. Snow passes behind it. A dory's place is beside ships, so this is rarely seen.
- The picture is the dory's pixels at today's size, enlarged by whole device pixels to the
  cell size, trimmed to the boat and its glow, never scaled by the terminal. It is sent as
  raw RGBA: no zlib is in the dependency tree.
- The adapter keeps each picture while it is placed, writes a placement only when it is new
  or moved, and forgets all of it after a full repaint, which frees pictures in kitty, sending
  them again in the same synchronized update.
- The cell size is the window's pixels over its cells, rounded down, from the in-band resize
  report. Without it, or without a yes to the graphics query written at start, no dory is
  drawn and no graphics command written. The query goes out before the text-size probe, so
  nothing waits for it, and a late answer is read by the input decoder, never by the shell.
- Every way out, a panic included, deletes the pictures by their range of ids.
- Gallery pictures lay the sprites over their frames, so they show what a terminal shows.

## Alternatives

- **Cut the picture around the text.** More uploads or a source rectangle per placement, for
  a sliver of a boat.
- **Put pictures under the text** (negative z-index). A label's backing would not hide them
  the same way in every cell, and the snow's cells would lie over the boat.
- **Let the adapter find the text under a sprite.** It would have to guess which glyphs are
  picture and which are words.
- **Draw cells where no picture can be shown.** A second renderer to keep correct.

## Consequences

A dory no longer makes any cell change. A terminal without kitty's graphics shows no dories.
A label that moves over a dory hides it until it moves on. Anything new that lies over the
picture must be given to the composer's `cover`.
