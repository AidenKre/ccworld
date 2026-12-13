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
  owner, 2026-12-12); scenes with no snow keep 10%. A hard 15% was tried at the owner's
  request and failed: the hunt's rule 6 measured 824 of 5440 cells (15.15%) in
  `a_lost_oracle_still_takes_a_hook_for_a_ship_that_may_sail`, and the quick test's
  136 x 40 full, frozen scene at 5 frames a second measured 15.05% before normal's flakes
  were thinned from 1,455 to 1,400 (14.79% after). The bench's default scenes carry normal
  snow and are judged against the snow limit.
- With a settings screen or token table open, `wants_snow_frames` is false and `snow_frame`
  draws nothing: the snow moves at the tick rate behind the box.

## Alternatives
- Hunting with the snow off, so the hunt's own budget does not meet the snow: rejected, the
  hunt is meant to run the harbour a person sees, and normal is the default.
- Lowering normal's density further, or lowering it only at small sizes: only the 1,455 to
  1,400 step was needed; more would change the look the owner approved in issue #313.
- Judging the default scenes against 15% only for the bench lines and keeping 10% for the
  rest: the bench's default scenes now have snow, so a 10% limit would fail them; the limit
  follows the snow, as in decision 0112.
- A hard 15%: the hunt reached 15.15%, so the owner may revisit it.

## Consequences
Supersedes the snow part of decision 0063 and the paragraph of decision 0123 on a box open
over the harbour. The rest of 0123 (snow-only frames between ticks) stands.
The bench's default scenarios now carry normal snow, so their changed-cell figures move: the
pins are 136 x 40 12.5%, 204 x 60 9.1%, 272 x 80 5.5% and 408 x 120 3.1%, all inside the
20% limit. The busiest quick-matrix scenes measure 15.56% (136 x 40, full, frozen, 10 frames a
second, 40 frames; above the goal, under the limit), 14.65% (the same at 5 frames a second) and
14.49% (basic, open, 10 frames a second); the hunt's worst is 15.15%.
The CPU of the box-open rule is not measured. `ccworld bench --live 60` on a machine at load
average about 12, before (main) and after (normal snow, 598 frames against 300): 136 x 40
1.51% and 0.99% before, 1.77% and 1.38% after, RSS 12.7 MB before and 13.4 MB after; 272 x 80
1.88% and 1.73% before, 1.75% and 2.41% after, RSS 24.3 MB before and 26.3 MB after. The
default snow adds about 0.2 to 0.5 points of CPU and sits at 1.4 to 2.4% against a budget of
2% and a goal of 1%: whether normal stays the default is the owner's decision.
