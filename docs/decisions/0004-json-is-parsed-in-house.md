# 0004. JSON is parsed and written in-house, with order and number text kept

Date: 2026-12-03
Status: accepted

## Context

ccworld reads Claude Code's JSON files and edits one of them: `settings.json`, to install
its hooks and later restore it. A rewrite must change as little of the user's file as
possible, so duplicate keys, key order and number text (`1e3`, `1.50`, `-0`) have to
survive. Claude Code writes that file with `JSON.stringify(v, null, 2)`, so a pretty writer
with a two-space indent reproduces the output of a typical file (`to_pretty()` plus a trailing
newline). It is not guaranteed for every file: a lone surrogate escape is read as U+FFFD, for
one. Restoring a file exactly relies on keeping its original bytes (ADR 0007, task 40), not on
the writer.

AGENTS.md says to reach for the standard library first, and CONSTRAINTS.md counts every
external crate as permanent weight. Measured on the candidates:

- `serde_json` adds 5 crates and 61 KB to the binary; with `preserve_order` it adds 9 crates
  and 63 KB. Even then it drops duplicate keys and rewrites number text, so the structural
  fallback in setup would change more of the user's file than it needs to.
- `tinyjson` and `miniserde` keep neither key order nor raw number text.

## Decision

JSON lives in the `ccworld-json` crate with no external dependencies. `Value` keeps objects as
ordered member lists with duplicates and numbers as their source text. `parse` accepts
nesting up to `MAX_DEPTH`; `to_compact` and `to_pretty` write it back; accessors decode number
text by decimal arithmetic, so there are no float casts.

Duplicate keys follow JavaScript's `JSON.parse`, where the last wins: `get`, `get_mut` and
`set` act on the last occurrence, and `remove` removes every occurrence. `duplicate_keys`
reports a repeated key at any depth, so setup can refuse a file whose meaning an edit would
change. Number text is validated against the JSON grammar by `Value::number`, and the writer
emits `null` for a `Value::Number` holding anything else, so text cannot inject structure.

## Alternatives

- **`serde_json` for reading plus a splice editor for writing.** Two JSON stacks in one
  program, with the editor needing its own scanner anyway.
- **`serde_json` with `preserve_order`.** Still loses duplicates and number text, and costs
  the most.
- **`tinyjson` or `miniserde`.** Smaller, but they fail the order and number-text need.

## Consequences

One grammar of about ten productions is ours to maintain, and the parser and writer are
tested against each other with a mutation loop. Throughput is not assumed: `bench` measures
it. Revisit if the files ccworld reads grow in ways that make the parser a measured cost, or
if the grammar needs more than it has now.
