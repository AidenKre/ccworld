# 0016. Pasted text is one bounded input, never keys

Date: 2026-12-06
Status: accepted

## Context

Without bracketed paste a terminal sends pasted text as keystrokes, so a pasted `q` quits,
`s` opens settings and a newline saves a rename. The terminal adapter switches mode 2004 on
at start and off at every exit. The owner first wanted every paste ignored (R44), then
amended it: in the rename editor the text is inserted as plain text.

## Decision

The decoder in `crates/term` turns everything between the start and end markers into one
`Input::Paste(String)`. It leaves out control characters (newlines and escape bytes among
them) and bytes that are not UTF-8, keeps at most `PASTE_KEEP` (256) characters, and reads on
to the end marker so the rest of the paste never becomes keys. A paste whose end marker has
not come after 1 MiB (`PASTE_LIMIT`) gives no input at all. The app routes the input by
mode: the rename editor appends it as typed characters, cleaned and counted in cells as typing is, up to the editor's
cap (`MAX_NAME`, 24 cells); the paste ends at the first character that does not fit; the map,
the settings screen and every other time drop it. A paste never saves, cancels, quits or
opens a screen.

## Alternatives

- **Pass the raw paste to the app and strip it there.** Moves terminal escape knowledge out
  of the adapter and allocates as much as the person pastes.
- **Replace newlines with spaces.** The owner chose removal; a name is one line.
- **Give a truncated paste's first characters.** Half a paste of unknown origin is a worse
  surprise than none.

## Consequences

A new text field takes `Input::Paste` the same way the editor does and must state its own
cap in the unit it draws in. Nothing outside `crates/term` names the markers. The bound is in the adapter, so no
field can be made to hold an unbounded string by a paste.
