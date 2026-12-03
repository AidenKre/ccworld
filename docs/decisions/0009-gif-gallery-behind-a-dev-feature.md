# 0009. The GIF gallery is a module behind an off-by-default feature

Date: 2026-12-03
Status: accepted

## Context

The owner wants to see every animation and visual event of ccworld (a ship's state change,
the beam, the lamp, labels, the HUD) without running it against live sessions, and to tick
off what each must look like. Each visual task adds an entry, so the tool has to be cheap to
extend and must reach the art and the screen code directly. It is for development only:
ccworld is meant to be light, and the release binary should not carry an encoder nobody
running it uses. The dependency tree has no external crate.

## Decision

`crates/ccworld/src/gallery.rs` (with `gallery/`) holds a std-only GIF89a encoder, a raster of
text `Frame`s, an entry registry and the page writer. `lib.rs` declares it as
`#[cfg(any(test, feature = "gallery"))]`, the `gallery` feature is not in `default`, and the
runner is `examples/gallery.rs` with `required-features = ["gallery"]`. `make gallery` writes
`<name>.gif` per entry and `README.md` to `target/gallery/`. Output is deterministic: no clock,
no hash-ordered maps, entries in registry order.

GIF over other formats because one markdown page shows it inline and animated in any previewer.
Colours are exact while a frame set uses at most 256 (a global table), else exact per frame,
else a fixed 3-3-2 table, so a colour seen in the gallery is the colour drawn.

## Alternatives

- **A separate workspace crate.** It could not reach the app's private art and screen code
  without making all of it public, and it is one more crate to build and lint.
- **A `ccworld gallery` subcommand.** Simple to run, but it ships the encoder to every user.
- **The `gif` or `image` crate.** Saves about 150 lines of LZW, but adds dependencies to a tree
  that has none, for a development tool; the encoder is small and fully tested.
- **PNG frames or asciinema casts.** PNGs do not animate on the page; casts need a player and
  show cells, not the pixels the art draws.

## Consequences

Plain `cargo test`, coverage and mutation testing compile and test the gallery, while
`cargo build --release` leaves it out, so `strings` on the release binary finds no
`NETSCAPE2.0`. A visual task adds `gallery/<module>.rs`, declares it in `gallery.rs` and adds
one line to `gallery/entries.rs`. GIF's 256-colour limit means gradients are quantised; revisit
if an animation needs more colours than that per frame (APNG would be the next step).
