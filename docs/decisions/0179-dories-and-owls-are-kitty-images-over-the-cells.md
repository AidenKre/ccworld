# 0179. Dories and owls are kitty images drawn over the cells of the harbour

Date: 2026-12-22
Status: proposed; the owner answers the questions at the end

## Context
A small sprite drawn in cells of two colours loses its shape: in the harbour a dory's sail, mast, hull and lantern merge. Issue 302 asked whether the sprites can be kitty graphics-protocol images over the harbour of cells, and what that costs. The prototype is commit `23486fc1` (branch `spike/302-sprite-images`, never merged). It was run with kitty 0.51.1 on an Apple M4 Pro, in a kitty of its own, with the bench's made-up fleet and dories as stand-ins. Every picture below was taken with `kitten @ screenshot`, kitty's own rendering of its window.

## Decision
Draw dories, and owls after them, as images at z-index 1, uploaded at the exact device-pixel size. ccworld removes or crops the placement of a sprite that a label, a box or the token table would overlap. Nothing is built until the owner has answered the questions below.

**Commands** (`q=2` [asks for no replies](https://sw.kovidgoyal.net/kitty/graphics-protocol/#suppressing-responses-from-the-terminal); removing one placement is from the documentation and was not run):

| Use | Command | kitty's documentation |
|-----|---------|-----------------------|
| Upload once, RGBA, in chunks of 4096 | `ESC _G a=t,f=32,s=W,v=H,i=ID,q=2,m=1; base64 ESC \` then `ESC _G m=0; ... ESC \` | [transferring pixel data](https://sw.kovidgoyal.net/kitty/graphics-protocol/#transferring-pixel-data) |
| Place, and move with the same `i` and `p` | cursor to the cell, `ESC _G a=p,i=ID,p=N,X=x,Y=y,z=1,C=1,q=2 ESC \` | [display](https://sw.kovidgoyal.net/kitty/graphics-protocol/#display-images-on-screen), [layout](https://sw.kovidgoyal.net/kitty/graphics-protocol/#controlling-displayed-image-layout) |
| Remove one placement | `ESC _G a=d,d=i,i=ID,p=N,q=2 ESC \` | [deleting images](https://sw.kovidgoyal.net/kitty/graphics-protocol/#deleting-images) |
| Free an image on exit | `ESC _G a=d,d=I,i=ID,q=2 ESC \` | [deleting images](https://sw.kovidgoyal.net/kitty/graphics-protocol/#deleting-images) |

**Look.** At 136 x 40, 272 x 80 and 680 x 200 (cells of 20x40, 10x20 and 4x8 device pixels, one window of 2720x1600) the image shows the dory as drawn, where the cells show a blur of two colours. With a cell that divides by 2 across and 4 down, the image's pixels sit exactly on the harbour's. `X` and `Y` give the position inside the cell and must be smaller than the cell. With a cell that does not divide (11x21 at font size 11), kitty's glyphs split the cell unevenly (the upper quarter block ends at row 4, the octant below it starts at row 5), so an image can be a device pixel off the harbour; the sprite still looks right. Scaling with `c` and `r` blurs: a two-colour test image came out with 225 colours. So the image is built at the device size and never scaled by kitty. The lantern's glow adds light in cells and is alpha-blended in the image, so it looks a little warmer and more solid.

**Stacking**, each seen in the window. Every cell of the harbour has its own background colour.

| z-index | Result |
|---------|--------|
| 0 or more | Over everything: glyphs, labels, snow, hulls, the settings box, the token table. Transparent image pixels show what is under. |
| -1 down to -1073741824 | Over cell backgrounds, under glyph foregrounds. The harbour's dots, snow and hull detail show through the sprite; on a hull it is unreadable. A box's or label's letters lie on top, but its background does not hide the sprite. |
| below -1073741824 | Hidden under every cell that has a background colour, so never seen in the harbour. |

So no z-index puts a sprite over the water and under a label. With z=1, snow passes behind sprites; a dory's slot never overlaps its own hull; labels and boxes need ccworld to remove or crop placements.

**Resize, font size, hidden tab, exit, crash.**
- Erase-screen (`ESC [ 2J`), leaving or entering the alternate screen and a reset free the image data as well as the placements: a later `a=p` answers `ENOENT`, even for an image that had a placement. ccworld clears the screen on every full repaint, so it uploads again after each one, inside the same synchronized update. "Uploaded once" means once per full repaint. `a=d` and erasing lines keep the data.
- Resize without a repaint: placements stay at their cells and are clipped at the window's edge.
- Font size without a repaint: placements keep their cells but not their pixel size, so they no longer match. ccworld must upload at the new cell size; it already turns on in-band resize reports (mode 2048), which carry the window's size in pixels; its parser reads past them today.
- Hidden tab: the images do not show in another tab and are there on return. Placements stay without being written again (seen with a killed process), so ccworld can go on drawing nothing while hidden (record 0099).
- Normal exit: delete with `d=I`; leaving the alternate screen frees them anyway.
- Killed process (SIGKILL): the images stay on the alternate screen it left behind, until that screen is left or reset. Leaving it removed them.

**Cost** at 680 x 200, 5 frames a second plus the snow frames. Every sprite moves one picture pixel on every frame, far more than real dories do. "ccworld" is the prototype: the real composer, diff and write, without reading sessions. "Cells" is today's dory painting. Each variant ran three times for 60 s, interleaved. In round 1 the window was focused; in round 3 it was not (it was probably covered), so the two are given apart. The machine was never quiet: load average 2 to 28. ccworld's work is also given as instructions retired, from two 30 s runs on a terminal nobody draws, which load hardly moves. kitty at rest (the same window showing nothing) used 0.0% CPU and 128 MB.

| Sprites | As | Bytes/s | ccworld CPU, % of a core (range of 3) | ccworld M instructions/s | kitty CPU above rest, % (focused / not) | ccworld memory, MB (range) | kitty memory, MB (focused / not) |
|----|--------|---------|-------------|-------|-----------|----------|-----------|
| 0  | cells  | 303,000 | 0.95 to 2.3 | 170.0 | 3.0 / 1.5 | 14 to 16 | 303 / 137 |
| 0  | images | 303,000 | 0.95 to 3.3 | 169.9 | 3.1 / 1.7 | 13 to 24 | 325 / 139 |
| 12 | cells  | 324,000 | 1.7 to 3.8  | 173.0 | 3.1 / 2.0 | 17 to 24 | 321 / 136 |
| 12 | images | 306,000 | 1.4 to 3.7  | 170.6 | 3.0 / 2.0 | 21 to 24 | 340 / 171 |
| 48 | cells  | 382,000 | 1.2 to 4.3  | 180.8 | 3.1 / 2.5 | 14 to 20 | 311 / 136 |
| 48 | images | 315,000 | 1.1 to 3.5  | 171.9 | 3.1 / 4.4 | 15 to 20 | 345 / 170 |

What the figures support: 48 moving images add 12 KB/s and about 2 M instructions/s, where 48 in cells add 79 KB/s and 11 M. ccworld's CPU time and memory do not tell the variants apart: the spread between rounds is larger than the difference. kitty's CPU does not differ while focused; the one unfocused run of 48 images (4.4%) against 2.5% for cells is a single figure and not explained. kitty holds 20 to 35 MB more with images.

An upload is not in these figures. With the prototype's 29 x 27 picture-pixel box, the two pictures (facing left and right) are 33 KB together at 680 x 200 and 835 KB at 136 x 40, sent again after every full repaint; a box trimmed to the boat, or compression, would shrink that (not tried).

## Alternatives
- **Sprites in cells, as today.** Cheaper to build and needs no kitty feature; the look is what the owner rejected.
- **z=-1.** Needs no hiding under boxes' letters, but the harbour's glyphs cut through the sprite.
- **[Unicode placeholders](https://sw.kovidgoyal.net/kitty/graphics-protocol/#unicode-placeholders).** Images that are cells, so text overwrites them. From the documentation, not tried: a placeholder takes the cell's glyph, leaving one background colour under the sprite, and it moves by whole cells.
- **Scaling with `c` and `r`** from one upload for every cell size: blurs.

## Consequences
ccworld gains terminal-specific drawing, which belongs behind `ccworld_term`. It must know the cell size in pixels, track which text and boxes lie over each sprite, and upload again after every clear. There is no fallback for terminals without images. Revisit if kitty stops freeing images on erase-screen, or gains a layer between cell backgrounds and text that glyphs do not cut through.

**For the owner to decide**
1. Accept that snow passes behind a sprite.
2. Under a label or box, hide the whole sprite (simplest) or crop it to the cells left free.
3. Accept up to one device pixel of misalignment at cell sizes that do not divide.
4. Accept kitty's extra memory and the upload after every repaint.

**Not checked:** other kitty versions; other displays; a remote (ssh) session; GPU time and energy; the real session-reading app with images; an owl picture (only a plain block, which behaves as any image).
