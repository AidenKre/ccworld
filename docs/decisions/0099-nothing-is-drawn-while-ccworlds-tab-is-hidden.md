# 0099. Nothing is drawn while ccworld's tab is hidden

Date: 2026-12-10
Status: accepted

## Context

ccworld composes and presents a frame 5 times a second, also while another kitty tab is in
front of it and nobody can see them.

Read in kitty 0.51.1's source: a tab switch calls `focus_changed` on the active window of the
tab left and of the tab entered (`tabs.py`, the `active_tab_idx` setter), and that writes
`CSI O` or `CSI I` to a window that asked for focus reports (`screen.c`). So a switch to
ccworld's tab is reported to it, if it is that tab's active window. A switch away looks like
any other loss of focus, such as a switch to another app with ccworld still on screen. In
`ls`, a tab's `is_focused` is true only while its OS window has keyboard focus; `is_active`
says which tab is showing.

## Decision

- After a loss of focus ccworld asks kitty every 2 s, on the remote-control worker, for `ls`.
  It is hidden only if the tab holding its own pid is not the active one of its OS window and
  another tab there is. The pid finds the window, not `KITTY_WINDOW_ID`.
- Hidden stops composing and presenting and nothing else. A focus report, an answer of
  anything but hidden, or 5 s without an answer starts drawing again, at once, with every ship
  straight at its slot and every effect that began unseen counted as old.
- A "hidden" answering a question asked before the last focus gain is ignored.
- Every doubt draws: no socket, no answer, an unreadable one, a pid in no window.
- The app knows only `request_visibility` and a yes or no; kitty stays in the adapter.

## Alternatives

- **Pause on loss of focus alone.** It would freeze a harbour that is in plain view on a
  second screen or in a split.
- **Ask all the time.** A hidden tab has always lost focus first, so questions asked with
  focus could only be answered no.
- **Find the window by `KITTY_WINDOW_ID`.** Under tmux, or in a terminal started from a kitty
  shell, it names a window ccworld is not in, and could pause a picture in view.
- **kitty's watcher hooks** would push the change, but need a Python file in the person's
  kitty configuration.

## Consequences

- A ccworld that has had no loss of focus, such as one started in a background tab, draws
  until it has one.
- A split that shares the tab but never gets focus back is drawn again by the next question,
  within about 2 s.
- Minimised and covered windows, and a split hidden by a zoomed layout, are still drawn.
- Paused ticks count no frames in a profile, so a run's saving shows in its CPU figure.
