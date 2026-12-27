# 0199. The window title names who waits, and the one before is kept on kitty's title stack

Date: 2026-12-24
Status: accepted; adds to 0099, 0185 and 0190

## Context
While ccworld's tab is hidden nothing is drawn, and a notification is gone once dismissed. The
tab's own title is in sight from every tab. kitty shows the active window's title there, unless
the person named the tab. Session names are untrusted text.

## Decision
Every tick the app gives the terminal a title: `2 need you: api, web` for the blocked and failed
sessions, else `ccworld`. The terminal writes it (OSC 2) only when it differs from the last one
written and never while the terminal is not reading; a title it could not write is tried again.
Before the first it pushes the old title (`CSI 22;2t`) and on every way out after that it pops
it (`CSI 23;2t`). kitty 0.51.1 was checked for both by feeding its own screen parser: it reports
the push and the pop to the window, which keeps a stack of ten titles. Names lose control and
text-reordering characters and are cut.

## Alternatives
- **Finished turns too.** They wait for a look, not for an answer, and most of a day has one.
- **Writing the title only when the picture is drawn.** It would stand still exactly when it is
  read.
- **Restoring a fixed title on exit.** ccworld does not know what was there.
- **Pushing at the start, beside the window's mark.** Nothing is owed until a title is set.

## Consequences
A process killed outright leaves its last title until something sets another, which a shell with
kitty's integration does at its next prompt. A terminal without the title stack would keep the
last title too.
