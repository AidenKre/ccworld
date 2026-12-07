"""More pty end-to-end cases: arrow keys and Ctrl-C through a real terminal.

Run by e2e-pty.py with the helpers of e2e_pty_lib.py. Standard library only. Must not touch the
real home directory or the live terminal; every case builds its own sessions in a temporary
directory through `Run`.
"""

import os

from e2e_pty_lib import Run, expect, panel, restored

FOUR = ("smokeship", "northwind", "oakhaven", "pelican")
# One walk over the harbour in each of the four directions; each step is (arrow, letter).
WALK = (("up", "k"), ("up", "k"), ("left", "h"), ("down", "j"), ("right", "l"), ("right", "l"),
        ("down", "j"), ("left", "h"), ("up", "k"), ("left", "h"), ("down", "j"), ("right", "l"))


def walk(binary, keys):
    """The selected name after each step of WALK, pressing `keys` (a list of one key per step)."""
    run = Run(binary, names=FOUR)
    try:
        run.settle()
        seen = [panel(run.until(lambda s: panel(s) is not None, "no detail panel"))]
        for key in keys:
            seen.append(panel(run.after(key)))
        run.send("q")
        restored(run, run.wait_exit(), 0)
        return seen
    finally:
        run.close()


def case_arrows(binary):
    """CSI and SS3 arrows move the selection exactly as k j h l do, step by step."""
    # Ships drift while the walk runs, which now and then turns one close choice the other way
    # (3 in 40 comparisons over 20 runs), so a mismatch is tried again; a wrong key fails every time.
    for attempt in range(4):
        letters = walk(binary, [letter for _, letter in WALK])
        expect(len(set(letters)) >= 3, "the letter walk barely moved: %r" % letters)
        csi = walk(binary, [arrow for arrow, _ in WALK])
        ss3 = walk(binary, ["ss3_" + arrow for arrow, _ in WALK])
        if csi == letters and ss3 == letters:
            return
    expect(csi == letters, "CSI arrows %r differ from h j k l %r" % (csi, letters))
    expect(ss3 == letters, "SS3 arrows %r differ from h j k l %r" % (ss3, letters))


def case_ctrl_c(binary):
    """Ctrl-C cancels an open rename without saving, then a second one ends with the terminal restored."""
    run = Run(binary)
    try:
        run.settle()
        before = panel(run.until(lambda s: panel(s) is not None, "no detail panel"))
        run.send("r")
        run.until(lambda s: s.has("Esc cancel"), "rename not open")
        run.send("zz")
        run.until(lambda s: s.has(before + "zz▏"), "typed text not shown")
        run.send("ctrlc")
        run.until(lambda s: not s.has("Esc cancel") and panel(s) == before, "ctrl-c did not cancel rename")
        expect(run.child.poll() is None, "the first ctrl-c ended the program")
        names = os.path.join(run.state, "names.json")
        saved = open(names).read() if os.path.exists(names) else ""
        expect("zz" not in saved, "cancelled name was saved: %r" % saved)
        run.send("ctrlc")
        restored(run, run.wait_exit(), 0)
    finally:
        run.close()


CASES = [("arrow keys", case_arrows), ("ctrl-c from the editor and the fleet", case_ctrl_c)]
