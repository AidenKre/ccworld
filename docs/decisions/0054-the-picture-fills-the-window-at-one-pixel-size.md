# 0054. The picture fills the window at one pixel size

Date: 2026-12-09
Status: accepted

## Context

The harbour had two sizes: a coarse picture of 136 x 40 cells, centred with black borders in
any bigger window, and a fine one of 272 x 80 cells with labels at text scale 2 (kitty's text
sizing), chosen only when the window was at least that big and the terminal answered the
probe. Between the two sizes, and beyond them, the window was part black. The owner asked for
the harbour to fill the window, and for the top bar and the panel's bottom border to reach the
first and last rows, at any size from 136 x 40 up (tracking issue #217).

## Decision

A window of `cols` x `rows` cells, at least 136 x 40, shows a picture of `2 * cols` x
`4 * rows` pixels with its top left at cell (0, 0): one pixel per eighth of a cell, whatever the
window. `View::sized(cols, rows)` makes it. The island and the ships keep their size in
cells (`s = 133`, the zoom of the 136 x 40 view), so a larger window or a smaller font shows
more sea round them, as if zoomed out. The horizon stays at row 26 and the last sea row is 12
pixels above the bottom; the island's anchor row is `hz + (bottom - hz) * 60 / 122`, which is
86 at 40 rows, so every frame at 136 x 40 is what it was and `View::sized(136, 40)` equals
`View::new(1)`. The text layer (top bar, panel, labels) is a grid of the window's size, at text
scale 1. The `Composer` holds the one scene of the size it last drew and builds a new one when
the size changes; `fit(cols, rows)` says only whether the window holds the picture.

## Alternatives

- **Scale the picture up to the window** (more pixels per art pixel). Rejected by the owner:
  a smaller font would then look the same as a larger one, and the art would blur or turn blocky.
- **Keep the fine mode for windows of 272 x 80 and more.** It needs a terminal feature that
  some kitty versions lack, doubles the art in a way that shows less of the harbour, not more,
  and leaves every size between the two with borders.
- **One scene per size kept for the next resize.** A drag across a window's edge passes
  through many sizes, and each scene holds three canvases and a land mask, so the cache would
  grow with the drag.

## Consequences

- `Fit::Fine`, the `k` of `compose`, the text scale 2 labels and the 272 x 80 picture of
  doubled art are gone. `Caps::text_scale` and the probe in the term crate stay: nothing
  needs them now, and removing them is a change of its own. `overlay_text` still takes a text
  scale, which the app always passes as 1.
- Slots, sea routes and the sail edges are still the 136 x 40 ones: in a bigger window the
  ships lie beside the island as before and sail in from -160 and 432 in world units, which
  is inside the picture (later steps of the tracking issue move them).
- The scene is built when the size changes, in the tick that sees the new size: measured in
  a debug build it takes 50 ms at 136 x 40, 211 ms at 272 x 80 and 473 ms at 400 x 120 (a
  release build is several times faster). A resize drag repeats it per size passed.
- Bytes written a frame, the full fleet at the plan limit, mean over the counted frames: 13.3 KB at
  136 x 40, 18.2 KB at 272 x 80 and 25.1 KB at 400 x 120, against a budget of 40 KB; the share of
  cells that change falls from 7.8% to 2.1% as the window grows, as the text is a smaller part.
- The swell wraps round the picture's width, and the scene clock wraps every 54672 s, a
  multiple of the wrap only for a picture 272 pixels wide: in other windows the swell jumps
  once when the clock wraps, about every 15 hours. Left to the density work of #223.
- The pixel count, and so the cost of a frame, grows with the window.
