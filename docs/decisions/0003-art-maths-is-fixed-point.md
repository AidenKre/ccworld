# 0003. The art's maths is integer fixed point, with an in-house sine table and RNG

Date: 2026-12-03
Status: accepted

## Context

The art is drawn into pixels whose checksums are pinned in tests, and those tests run on
macOS and Linux. Apple's libm and glibc return `sin`, `cos` and `powf` results that differ in
the last bits, so a float computation can land a pixel one place over on one platform only.
Turning a float into a pixel coordinate also needs a float-to-integer cast, which the
pedantic lints in CONSTRAINTS.md reject, and the floor guard forbids suppressing them.

## Decision

All art and geometry maths uses `world::fixed::Fx`, an `i32` in 1/256 units, with sine and
cosine read from a pasted quarter-wave table, square roots from `isqrt`, powers on `[0, 1]`
from repeated square roots, and randomness from `world::rng` (splitmix64 and a stateless
`hash2`). Narrowing uses `try_from` with an explicit fallback. Floats appear only in tests,
as the reference in tolerance checks.

## Alternatives

- **Floats with one cast helper behind `#[expect]`.** It is a suppression, which the floor
  guard forbids, and it still leaves the checksums to each platform's libm.
- **Float polynomials instead of libm.** Deterministic if written carefully, but every
  pixel still needs a float-to-integer conversion, and the operation order would have to be
  guarded against compiler changes.
- **A crate for fixed point or RNG.** The whole need is a few hundred lines; a dependency is
  permanent weight and needs approval.

## Consequences

The code is lint-clean with no suppressions, and every picture is bit-identical on every
platform, so a checksum test fails only when the art really changed. Constants from the
reference art (Python, floats) are multiplied by 256 by hand, and its `sin`, `** 0.55`,
`hypot` and `random.Random` cannot be matched bit for bit: one-pixel differences from the
reference art are accepted. `TAU` is 1608, so `sin` repeats exactly every `TAU` and drifts
from true radians by under 1/256 within one turn. Scene time reaches the art as seconds
wrapped every `CLOCK_WRAP_MS` (54672 s, about 15 hours; `secs`), a whole number of every
animation period, so the wrap is an ordinary step. Revisit if the art needs
precision beyond 1/256 that a wider fixed-point type cannot give.

The outputs of `world::fixed` and `world::rng` are frozen: the sine table, every rounding
rule, splitmix64's constants, how `below`, `range`, `unit` and `uniform` map draws to
numbers, and `hash2`'s key packing. Art checksums depend on all of them, and tests pin
them. Changing any result needs a new decision record and re-pinned checksums.

`pow_unit` costs about 144 ns a call (release, Apple silicon), so per-pixel art uses
`pow_table` once per exponent. `polygon_spans` and `line_points` do work proportional to
their extent, off screen or not, so the canvas clips before calling them.
