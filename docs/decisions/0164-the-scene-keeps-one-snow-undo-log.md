# 0164. The scene keeps one snow undo log

Date: 2026-12-14
Status: accepted

## Context

On a large canvas the base restore put back each block snow had touched, and the encoder
compared each of those blocks with its previous pixels. This included still flakes over an
unchanged backdrop. Block iteration and composing into the last frame still do that work.

## Decision

The scene owns the log for the snow currently on its canvas. A whole paint of a tracked scene
undoes the log before any sea scratch or base restore, then lays the snow again after the
fleet and light. Snow reports changes to the encoder at the old and new places of flakes
that moved or changed strength. Snow-only writes do not enter the base restore list. A snow
frame updates the same log and supplies its changed cells directly to the encoder.

## Alternatives

Restoring whole blocks from the base also undoes snow, at the cost of restoring and comparing
blocks whose only drawing was a still flake. Keeping a second log for snow frames would require
the tick to identify which log belongs to the pixels on the frame.

## Consequences

Any replacement of the snowfall must report the old log's pixels, including a switch to off.
Drawing underneath or over the snow still uses ordinary tracking. Its blocks are put back in
full, including places where the log restored a pixel it originally found on a ship or under
an overlay. A base rebuild reports every block.
