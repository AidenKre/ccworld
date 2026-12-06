# 0007. Setup restores the settings file byte for byte

Date: 2026-12-03
Status: accepted

## Context

`ccworld setup` edits Claude Code's `settings.json`, which belongs to the user and may be
hand-formatted, kept in a dotfile repository behind a symlink, and edited by Claude Code and
by the user later. Re-serialising JSON cannot reproduce arbitrary formatting (indent, key
spacing, a missing trailing newline), yet the quality bar requires that install followed by
remove leaves the file as it was.

## Decision

**Images.** Install saves the exact bytes of the file before (`before`, or a marker that
there was no file) and the exact bytes it wrote (`after`), in ccworld's private state
directory (`setup/<id>/`, see `setup::files`). The `before` image is saved before the file is
written. `<id>` is 16 hex digits of the FNV-1a hash of the canonical Claude config directory,
so `CLAUDE_CONFIG_DIR` pointing elsewhere keeps its own images and neither directory's
restore touches the other's. Copies an earlier build kept directly in `setup/` are not read:
nothing was released with that layout, so `remove` on such an install falls back to the
structural removal below.

**Remove.** If the file still equals `after`, write `before` back, or delete the file when
it was absent. Otherwise (the file changed since, a `before` image is missing, or the
`before` image itself holds ccworld hooks) remove structurally: take ccworld's entries out of
the parsed value, write it pretty-printed with a trailing newline, and tell the user the
file was reformatted. Structural removal also drops a pre-existing empty `"hooks": {}` or
empty event list; Claude Code behaves identically without them.

**Second install.** The first `before` image is the pristine one and is never replaced
while the file is still what the last install wrote: then only `after` is updated, so a
moved binary installs again and remove still restores the original. If the file differs
from `after` and already holds ccworld entries, both images are cleared and the later
removal is structural, because a `before` taken now would contain our own hooks. If it
differs and holds none, the current bytes become the new `before`.

**Symlinks.** Writes go to the file a link points at, so the link survives. A symlinked
`settings.json` is never deleted (the link would dangle): removal falls back to the
structural edit written through the link.

**Safety.** Settings with duplicate keys, invalid JSON, a non-object, too large or not a
regular file are refused with the path named, changing nothing. A binary path with a quote
or a control character is refused; one under a `target/` directory or the temp directory
draws a warning; the path is never canonicalised, because Homebrew paths change on upgrade.

## Alternatives

- Re-serialise only: loses the user's formatting, so the byte-for-byte test could not pass.
- Restore from a backup alone: loses every edit made after install, including Claude Code's
  own writes. The `after` comparison restores exactly only when nothing else changed.

## Consequences

Remove is exact in the common case and still correct, with a reformat, in every other. The
images hold settings that may contain API keys, so they are kept 0600 in a private
directory. Revisit if Claude Code starts rewriting its settings file on its own often enough
that the structural path becomes the usual one.
