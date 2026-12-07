# 0017. A dialog that cannot be seen gets no keys

Date: 2026-12-06
Status: accepted

## Context

Below 136 x 40 cells the picture is replaced by one size message (R30). The settings screen
used to be drawn over that message and keep its keys, and the rename editor stayed open
under it. A setting changed and saved, or a ship renamed, with nothing on screen to show it
is a change the person cannot see being made. The owner decided that a dialog must not be
operable while it cannot be seen.

## Decision

While the window is too small the app draws only the size message. An open dialog (the
settings screen, the rename editor) receives no key and saves nothing; `q` and Ctrl-C quit and
every other key is ignored. The dialog keeps its state and is drawn again when the window is
large enough. The test is `fit(cols, rows, caps) == Fit::TooSmall`, asked of the terminal when
the key arrives, so the screen and the keys always agree about the same window.

## Alternatives

- **Draw the settings box over the message.** The earlier choice. It keeps the screen usable in
  a small window, but needs its own short notice for windows narrower than the box, and a
  rule-4 oracle that accepts two different pictures for one window.
- **Close the dialog when the window shrinks.** Simpler, but loses typed text and the row.

## Consequences

- Every new dialog is hidden by a too-small window and must be gated the same way.
- Rule 4 of the hunt expects the size message alone, whatever is open.
- The settings screen draws nothing in a frame smaller than its box.
- A click on a notification can still switch windows while the window is too small: it is not a key and changes no dialog.
