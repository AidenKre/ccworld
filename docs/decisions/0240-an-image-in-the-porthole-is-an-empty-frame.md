# 0240. An image in the porthole is an empty frame, and Enter goes to its tab

Date: 2026-12-30
Status: accepted; amends 0195

## Context

kitty 0.51.1 gives a picture in a window to `get-text` as
[Unicode placeholders](https://sw.kovidgoyal.net/kitty/graphics-protocol/#unicode-placeholders):
U+10EEEE per cell, with marks for its row and column and the image's id as colours. The box
showed them as rows of `?`. kitty lets no other window show the picture, and only visible
windows can be screenshotted.

## Decision

The parser reads placeholder cells into rectangles of one image each, and the box draws each
as an empty frame of its size with a label. Enter while looking closes the box and does what
Enter on the map does, so the label can name it; while typing, Enter is the session's and the
label names the session's kitty tab instead.

## Alternatives

- **Show the picture.** ccworld cannot get it.
- **Leave the cells blank.** Nothing would say that there is something to see.

## Consequences

An edge is left open where an image goes on above or to the left. That it goes on below or to
the right cannot be told, since placeholders do not say how large the image is. Two copies of
one image written without any marks look like one. At most 1000 rectangles of a screen are
framed.
