# 0013. The README's GIFs are committed, under a size budget

Date: 2026-12-04
Status: accepted

## Context

The README shows the harbour and its key animations as GIFs. GitHub renders a relative
image link only if the file is in the repository at that commit. The gallery (ADR 0009)
already draws every animation deterministically, but its GIFs are large: the full gallery is
about 40 MiB, and single entries reach 9.7 MiB. Every committed binary stays in the history
for every clone, and a regenerated GIF is a new blob.

## Decision

A fixed list of gallery entries is re-encoded at a smaller scale into `docs/media/`, and
those files are committed. `make readme-media` regenerates them from the code, and the same
build gives the same bytes. The budget is 1.5 MiB per GIF and 8 MiB for all of them. The
export fails when a file or the total is over, and a test fails when the README links a file
that is missing, over the budget or not in the export list.

## Alternatives

- **Generate the media in CI and publish them elsewhere** (a release asset, GitHub Pages, a
  media branch). The README would then show broken images in a clone, in forks and in any
  tool that renders it offline, and the links would need an address that outlives the branch.
- **Git LFS.** Not rendered by every viewer, and one more tool for a contributor to install.
- **Video (MP4, WebM).** Smaller, but GitHub does not play a linked video inline in a
  README, and a GIF loops with no player.
- **Commit the whole gallery.** About 40 MiB for no reader's benefit.

## Consequences

The pictures are always the ones the code draws, after someone runs `make readme-media` and
commits the result. Nothing in CI regenerates them, so a change to the art leaves the README
stale until that is done. The budget bounds how much history one regeneration can add.
Reconsider it if the README needs more than 8 MiB of pictures, or if the history grows
enough that a media branch becomes cheaper than the clones.
