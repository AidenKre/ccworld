# 0147. The settled paths are held as a folder and a file name

Date: 2026-12-13
Status: accepted

## Context

The settled ledger's path text was 1.3 MB of its 5.2 MB for 7,700 files, about 170 bytes
each, nearly all of it the folder the file is in, repeated for every file of the folder.

## Decision

A record holds a path as two spans of the text block: the folder with its trailing `/`, and
what follows the last `/` (the file name). The two joined are the path byte for byte. A
record whose folder is the same as that of one of the last eight records points at the same
bytes, since a session's subagents' folder comes between the files of its own folder.

Orders and lookups compare folder and name against a `Path` component by component, without
building the path. A path is built only for a name that is no component of its own (empty,
`.`, `..`), and where a caller is handed one: `Entries` and `Settled::paths` give
`Cow<Path>`, borrowed for a live cursor and for a path with only one part, owned otherwise.

## Alternatives

- **Strip the prefix every path has.** Saves under a third of what the folder does.
- **Keep `&Path` and a block of whole paths.** Cannot share the folder: a `Path` is one run of
  bytes.

## Consequences

- Counting, the saved bytes and what a load accepts are as before; the file is written in the
  same order with the same text.
- Saving the history builds one path for each file settled, freed before the next is built.
