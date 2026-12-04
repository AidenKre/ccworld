# 0012. ccworld's settings live in one JSON file, edited key by key

Date: 2026-12-03
Status: accepted

## Context

The user asked for a settings screen and for settings that also live in a file. Both need one
place on disk, a format, and a rule for writing a changed value back without losing anything
the user put there by hand.

## Decision

- The file is `$CCWORLD_CONFIG_DIR/settings.json`, else `$XDG_CONFIG_HOME/ccworld/settings.json`,
  else `<home>/.config/ccworld/settings.json`. Empty and relative values count as unset.
  `Paths::from_env` reads the environment once and keeps the directory in `Paths::config_dir`.
- The format is a JSON object, read through `ccworld-json`. Unknown keys are kept, in order.
  A bad value for a known key reads as its default and stays in the file until the user
  changes that key. New keys need no migration: a missing key is its default.
- A missing file is all defaults and is not created until the first change. A file that is
  not JSON, not an object, over 64 KiB or not a regular file gives all defaults and a short
  problem text, and every write is refused, so a file we could not read is never replaced.
- A write changes only the keys that differ from what was read, then goes through
  `sys::write_atomic` (mode 0600) after `sys::ensure_private_dir` on the parent (0700). A
  symlink is written at its target and stays a link, as `setup` does (0007). The file is
  written as pretty JSON with a trailing newline.

## Alternatives

- **TOML.** More pleasant to hand-edit, but needs a new crate or a second parser.
- **Rewriting the whole file from the known keys.** Simpler, but drops unknown keys and
  comments-by-convention keys the user added.

## Consequences

Hand-edited layout is normalised to pretty JSON on the first write that changes a key. The
file is re-read when its modification time or size changes, so an edit by hand shows up
without a restart.
