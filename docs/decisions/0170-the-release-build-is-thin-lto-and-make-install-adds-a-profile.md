# 0170. The release build is thin LTO, and `make install` adds a profile

Date: 2026-12-18
Status: accepted

## Context

With Cargo's defaults the release build has no LTO across crates, while the drawing loops call
from ccworld into ccworld-term. Measured on an M-series Mac in a 680 x 200 window, against the
release build with those defaults, in paired screens with the snow switch on. Every speed and
memory figure here is from dev builds (`FEATURES=dev`).

| Build | E-cycles/s |
|-------|------------|
| thin LTO and a profile | -1.95% +-1.10 |
| thin LTO alone | +0.69% +-1.10, no change |
| one codegen unit, no LTO | -0.15% +-1.10, no change |
| fat LTO and a profile | -0.24% +-1.81, with instructions +6.7% |

The builds of thin LTO alone and of one codegen unit were measured on other source: it also had
two `#[inline(never)]` changes, on `two_colours` and on the pick scan, which this code does not
have.

With thin LTO and a profile, footprint is unchanged within noise at 680 x 200 (+0.25 MB, floor
0.3) and at 136 x 40 (+0.12 MB). Speed at 136 x 40 is also unchanged within noise (-0.47%
+-1.17, on a repeat).

Fat LTO makes the compiler drop all vector arithmetic from `two_colours`, the hot colour split: it
has 36 `sub`, `mla` and `mul` `.4s` instructions without fat LTO and none with it.

## Decision

`[profile.release]` has `lto = "thin"` and Cargo's default codegen units. `make install` also
builds with profile-guided optimisation: an instrumented build runs `bench --live 30` at 680 x 200
and at 136 x 40 in an empty home, and six counted bench scenarios of 300 frames (half-iced sea,
the full fleet over frozen sea, and heavy snow, at both sizes), and the installed build is made
from that profile. The live runs have the default snow and no ice, so the scenarios add the paths
a real window takes at other times. The profile is made on the machine that installs, with the
pinned toolchain's `llvm-profdata`, and is not kept.

The instrumented build asks for the same Cargo features as the installed one and turns the bench
on with `--cfg feature="dev"`. Cargo puts the features into every symbol name of the crate and
the compiler finds a function's counts by that name, so training with `--features dev` for an
install without it would leave ccworld's own functions with no profile.

## Alternatives

- Fat LTO: the colour split loses its vector arithmetic, and the build with a profile showed no
  speed gain while running more instructions.
- One codegen unit without LTO: no change in speed.
- A profile checked into the repository: it goes stale with the code, and nothing would say so.
- `target-cpu=native`: the binary would suit one kind of machine.
- `panic = "abort"`: a hook's panic is caught so that it cannot reach the Claude session.
- Profile-guided optimisation in `cargo install` itself: Cargo has no way to run a training step.

## Consequences

LTO adds compile time to every release build: `cargo install`, `make gallery`, `make hunt`,
`make e2e`. No CI job makes one. `make install` compiles twice and trains for a minute and a bit.
Figures measured with a release build without LTO are not comparable with ones measured with it.
`cargo install` still works and gives the build without the profile: thin LTO alone measured no
change in speed. The gain of the profile on a build without `dev` is not measured. Revisit if a toolchain or Cargo change stops the profile from matching, if
the measured gain goes, if 136 x 40 measures slower, or if fat LTO keeps the vector arithmetic.
