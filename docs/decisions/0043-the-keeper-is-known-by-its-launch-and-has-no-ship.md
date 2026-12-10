# 0043. The keeper is known by its launch, and has no ship

Date: 2026-12-08
Status: accepted
Superseded in part by 0070: the keeper's label sits across the middle of the lighthouse island, not by the lighthouse.
Superseded in part by 0098: a working keeper's label shows its rate, not `keeper working`.

## Context

The keeper's own Claude Code session wrote a session file and fired ccworld's hooks like any
other, so it was drawn as a ship, took a berth and a place under the cap of twelve, and
`ccworld status --json` listed it to the keeper as one of the sessions it manages. The
lighthouse already stands for the keeper and opens it.

## Decision

The keeper is the session in the process the keeper's tab was launched as, as the launch
record in the state directory (`ccworld_keeper.tab`, 0033) says: its pid, while that process is
alive and started no later than two seconds after the record was last written. A process that
started later holds a reused pid and is another session. While the record has no pid (the
terminal's window list did not answer after the launch), the session whose id is the one the
launch gave with `--session-id` is the keeper. Its name and folder are never looked at.

Because the record is a file and the test is on the process, the keeper is known after ccworld
restarts, after `/clear` or resume inside it (a new session id in the same process), and when
another ccworld with the same state directory started it.

The keeper's session is not a ship: it is `FleetView::keeper`, with no ship, label, berth, place
under the cap or stop on the arrow-key walk, and `status` leaves it out. What it does is shown
by the lighthouse, in a label in the words of a ship label (`keeper working`, `keeper
permission 2m`) and in the lighthouse panel. A keeper that needs attention counts in "need you",
is a stop for Tab (on the lighthouse) and gets its notices as before. Its rate counts in the top
bar's t/s and its output in every usage share.

It is not counted in the top bar's session total: the total would otherwise be one more than
the ships on screen, and the label by the lighthouse already says that the keeper runs.

## Alternatives

- **The kitty user variable on the keeper's window.** Telling it needs the window list from
  kitty, a remote call that does not belong on the poll path and is missing outside kitty.
- **Reading each session's process arguments** for the keeper's settings file. One more `ps`
  per session on every probe, the cost the liveness probe is spaced out to avoid.
- **The name or folder.** A session of the user's named `keeper` or in the same folder would
  lose its ship.

## Consequences

A keeper started from another state directory (a different `CCWORLD_STATE_DIR`) is not known,
and is drawn as a ship. While the record has no pid, a `/clear` inside the keeper ends the
match by session id until the keeper is next launched; this needs a lost reply from kitty first.
The two seconds of slack let a pid reused within two seconds of the launch pass as the keeper.
