# 0202. Scrolling from the porthole is a closed set of steps, undone on the way out

Date: 2026-12-26
Status: accepted

## Context

The porthole shows one screen. Claude Code run fullscreen (`"tui": "fullscreen"`) is on the
alternate screen, where kitty keeps no scrollback, so `get-text` cannot give what has scrolled
away: the program has to scroll itself. Measured with Claude Code 2.1.358: `PageUp` and
`PageDown` move its transcript about half a screen, an SGR mouse wheel report moves it one
line, `Ctrl-End` returns to the live end, and an unsent draft survives all three. `Up`
recalls an earlier prompt.

## Decision

Looking at a session may send it scroll steps without `i`: line up, line down, page up, page
down and the live end. They are a kind of their own, apart from typed keys, so that looking
can never type: a line is a wheel report as text, a page is kitty's `page_up` or `page_down`,
the live end is `ctrl+end`. No arrow key is ever sent to scroll. A step passes the same checks
as a typed key (record 0196), and is sent only while `ls` says the window is on the alternate
screen; unsaid counts as no. Steps still waiting go as one send, capped, and up and down
cancel out.

A window this scrolled is owed its live end. It gets one, once, when the box closes, typing
starts, ccworld goes out of sight or quits, or the window is let go for any other reason
while it still holds the session.

The box's own view moves first, over the rows of the screen it has no room for, and only at
the screen's top is the session asked. The porthole handles `Up` and `Down`, and no mouse mode
is turned on: kitty turns the wheel on the alternate screen into those keys
([`fake_scroll`](https://github.com/kovidgoyal/kitty/blob/v0.51.1/kitty/keys.c), called from
`mouse.c` when the program tracks no mouse).

## Alternatives

- **kitty's scrollback.** The alternate screen has none.
- **Read the transcript.** It is not what the window shows (record 0195).
- **Turn on mouse reporting.** It would take the person's selecting and clicking from
  ccworld's window.
- **Pass any key through while looking.** A key meant for ccworld could then answer a dialog.

## Consequences

- The person's real window moves while somebody scrolls it in the porthole.
- ccworld does not know where the top of the transcript is, nor how far the session really
  moved. Steps up past the top are still counted, and after the session is back at its live
  end as many steps down do nothing before the view moves down again. `G` goes straight back.
- A window the person had scrolled themselves cannot be scrolled down from the porthole until
  it has been scrolled up there.
- A send that fails drops the window, which may then stay scrolled.
- A program the session has opened in its window, such as an editor on the alternate screen,
  is sent the same steps.
