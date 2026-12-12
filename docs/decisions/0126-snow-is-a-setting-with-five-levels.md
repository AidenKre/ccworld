# 0126. Snow is a setting with five levels, and a box open over the harbour holds it to the tick

Date: 2026-12-12
Status: accepted

## Context
The snow was a constant of the code: today's stepped flakes (decision 0063) in the
harbour, and the levels of decision 0112 only in the gallery and the bench. The owner chose
the look of the levels in issue #313, and issue #315 asks for them as one settings row.
Decision 0123 gave the fast snow frames of 100 ms; its paragraph on a settings screen or
token table doing the same found, at review, that a whole compose at 10 frames a second
doubles the whole-frame rate and cannot be shown within the CPU budget.

## Decision
- The settings file has a key `snow` holding `off`, `light`, `normal`, `heavy` or `extra`.
  A missing key, a wrong type or an unknown word is `normal`. The key is written only when
  the setting changes. The settings screen has a row `snow` (off, light, normal, heavy,
  extra heavy) that h and l step and wrap. A change, or a hand edit read within
  `PREFS_CHECK_MS`, takes effect on the next tick.
- Normal is the look that was called Medium in decision 0112. `world/weather.rs` (today's
  stepped flakes) is removed; every harbour, gallery sheet and bench scenario without a snow
  part of its own uses normal.
- Off draws no flake and no snow frame; the loop waits exactly as it did before the snow had
  levels.
- The changed-cells budget for scenes with snow is a hard 20% with 15% as the goal (the
  owner, 2026-12-12); scenes with no snow keep 10%. The bench's default scenes carry normal
  snow and are judged against the snow limit.
- With a settings screen or token table open, `wants_snow_frames` is false and `snow_frame`
  draws nothing: the snow moves at the tick rate behind the box.

## Consequences
Supersedes the snow part of decision 0063 and the paragraph of decision 0123 on a box open
over the harbour. The rest of 0123 (snow-only frames between ticks) stands.
The bench's default scenarios now carry normal snow, so their changed-cell figures move: the
pins are 136 x 40 12.5%, 204 x 60 9.1%, 272 x 80 5.5% and 408 x 120 3.1%, all inside the
20% limit; the quick matrix's busiest scenes are between the goal and the limit, and the
pull request lists them. The CPU of the box-open rule is not measured.
