# 0034. The built-in keeper lives in ccworld's configuration directory

Date: 2026-12-07
Status: accepted

## Context

The built-in profile's directory was open (0031), and nothing can be launched without one. It
will hold files the user may edit.

## Decision

The built-in directory is `keeper` in ccworld's configuration directory, made with mode 0700
on the first launch. A directory the user named is never made: the launch is refused until it
exists.

## Alternatives

- **The state directory.** It is for files ccworld rewrites, not ones a person edits.
- **The home directory or ccworld's working directory.** The saved approval would land among
  the user's own project settings.

## Consequences

Where the configuration directory is inside a git repository, as with kept dotfiles, Claude
Code saves the keeper's approval at that repository's root (0025).
