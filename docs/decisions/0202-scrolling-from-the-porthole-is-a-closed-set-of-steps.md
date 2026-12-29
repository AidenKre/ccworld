# 0202. Scrolling from the porthole is a closed set of steps, undone on the way out

Date: 2026-12-26
Status: accepted; amended by 0233 and 0234

## Context

The porthole shows one screen. Claude Code run fullscreen (`"tui": "fullscreen"`) is on the
alternate screen, where kitty keeps no scrollback, so `get-text` cannot give what has scrolled
away: the program has to scroll itself. Measured with Claude Code 2.1.358: `PageUp` and
`PageDown` move its transcript about half a screen, a single SGR mouse wheel report moves it
about a line but reports in one write accelerate (10 moved about 19 rows, 30 went to the very
top), `Ctrl-End` returns to the live end, and an unsent draft survives all three. `Up`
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

How far a session moved is never counted. A step down goes to the session until a screen
read after such a step, long enough after for it to be drawn (60 ms), shows the top half as
it was before: that is the live end, and further steps down move the box's own view. Each
step has a ticket, and each screen says the latest one it was read after. The bottom half is
left out because the spinner and the prompt change there by themselves. A screen whose top
half changes with no step to account for it proves nothing, so while it does a step down goes
to the session and moves the view as well. No word on the screen is read.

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
- ccworld does not know where the session is, only when a step down left it still. After the
  session is back at its live end, one or two presses are spent finding that out.
- A session that is streaming text at its live end never looks still: its view reaches the
  bottom because each step down moves both. If it is still scrolled up then, the view and the
  session go down together, and rows cut off above can be passed by; `Up` shows them again.
- A program that takes longer than 60 ms to redraw, or a transcript whose lines repeat, can
  look still when it moved. The view then goes down before the session has finished; at the
  view's bottom the steps go to the session again.
- Merged wheel reports accelerate, so a fast flick moves further than the steps asked.
- A window the person had scrolled themselves cannot be scrolled down from the porthole until
  it has been scrolled up there.
- A send that fails drops the window, which may then stay scrolled.
- A program the session has opened in its window, such as an editor on the alternate screen,
  is sent the same steps.
