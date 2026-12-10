# 0091. The ccworld window is marked by a kitty user variable

Date: 2026-12-10
Status: accepted

## Context
The owner wants one key that switches to ccworld from any kitty tab. Kitty can match a
window by title, by command line or by user variable.

## Decision
While the full screen is on, the window carries the user variable `ccworld` (`MARK`, written
after `ENTER` and before the text-size probe). `UNMARK` is written after `LEAVE` on every path that
gives the screen back, so quit, a signal and a panic remove it too. A key mapping matches
`var:^ccworld$`, anchored because kitty matches a variable by regular expression and an
unanchored `var:ccworld` also selects the keeper's window, whose variable is `ccworld_keeper`.

## Alternatives
- The title: ccworld's tab title changes, and any program in another window can set a
  title that matches.
- The command line (`cmdline`): it names the binary, which depends on how it was installed
  or started, and a window running `ccworld tokens` would match too.

A user variable stays with the window when it moves between tabs, and only the process
that runs in that window sets it. It is the same device the keeper's tab uses (0033).

## Consequences
`MARK` and `UNMARK` sit beside `ENTER` and `LEAVE`, not in them, so the test harnesses that
replay `ENTER` and `LEAVE` and the print-and-exit commands never set it. ccworld has no
suspend and resume of the screen today; a future one must write `MARK` again on resume.
