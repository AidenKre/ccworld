"""More pty end-to-end cases: arrow keys and Ctrl-C through a real terminal.

Run by e2e-pty.py with the helpers of e2e_pty_lib.py. Standard library only. Must not touch the
real home directory or the live terminal; every case builds its own sessions in a temporary
directory through `Run`.
"""

import os
import re

from e2e_pty_lib import (PASTE_END, PASTE_OFF, PASTE_ON, PASTE_START, Run, expect, panel,
                         restored)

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


SMALL = (30, 100)       # rows, cols: under the 136 x 40 the picture needs
SIZE_WORDS = "window too small: need 136 x 40, have 100 x 30"
MOVING = ("s", "r", "tab", "h", "j", "k", "l", "enter")
SETTINGS_ROW = re.compile(r"│([^│]*)│")


def shrink(run):
    """Shrinks the window and waits until the size message is the only thing drawn."""
    def only_message(shot):
        lines = [row.strip() for row in shot.rows if row.strip()]
        return len(lines) == 1 and SIZE_WORDS in lines[0]

    run.resize(*SMALL)
    run.until(only_message, "only the size message not drawn at 100x30")


def press(run, key):
    """Sends `key` to a window that draws nothing new, and gives the program two ticks to act."""
    run.send(key)
    run.pump(0.5)
    expect(run.child.poll() is None, "key %r ended the program while too small" % (key,))


def grow(run, want, why):
    """Grows the window back to 150x45 and waits for `want(shot)` on the picture."""
    run.resize(45, 150)
    return run.until(want, why)


def stored(run, *parts):
    """The text of a file under the temporary home or state directory, or '' when absent."""
    path = os.path.join(*parts)
    return open(path).read() if os.path.exists(path) else ""


def saved(run):
    """The names file and the settings file as they are on disk now ('' when absent)."""
    return (stored(run, run.state, "names.json"),
            stored(run, run.home, ".config", "ccworld", "settings.json"))


def settings_text(shot):
    """The text inside the settings box, row by row, without the moving scene around it."""
    return [m.group(1).strip() for row in shot.rows for m in [SETTINGS_ROW.search(row)] if m]


def quit_while_small(run, key):
    """Shrinks the window and ends the program with `key`: it still works, terminal restored."""
    shrink(run)
    run.send(key)
    restored(run, run.wait_exit(), 0)


def case_small_map(binary):
    """Too small: only the size message, s r Tab h j k l Enter do nothing, q quits; growing restores."""
    run = Run(binary, blocked=True, names=FOUR)
    try:
        run.settle()
        start = panel(run.until(lambda s: panel(s) is not None, "no detail panel"))
        disk = saved(run)
        shrink(run)
        for key in MOVING:
            press(run, key)
            expect(len([r for r in run.shot().rows if r.strip()]) == 1, "key %r drew more than the message" % key)
        back = grow(run, lambda s: panel(s) is not None, "no harbour after growing")
        expect(panel(back) == start, "selection %r after growing, was %r" % (panel(back), start))
        expect(not back.has("sea ice follows") and not back.has("Esc cancel"), "a dialog opened while too small")
        expect(saved(run) == disk, "something was saved while too small: %r" % (saved(run),))
        quit_while_small(run, "q")
    finally:
        run.close()


def case_small_settings(binary):
    """Settings open, window shrunk, keys pressed, window grown: settings still open and unchanged."""
    run = Run(binary)
    try:
        run.settle()
        run.send("s")
        before = settings_text(run.until(lambda s: s.has("sea ice follows"), "settings not open"))
        expect(len(before) >= 3, "settings box not read: %r" % before)
        disk = saved(run)
        shrink(run)
        for key in ("l", "j", "h", "k", "esc", "s", "enter", "tab"):
            press(run, key)
        back = grow(run, lambda s: s.has("sea ice follows"), "settings not open after growing")
        expect(settings_text(back) == before, "settings changed: %r, was %r" % (settings_text(back), before))
        expect(saved(run) == disk, "settings saved while too small: %r" % (saved(run),))
        quit_while_small(run, "ctrlc")
    finally:
        run.close()


def case_small_rename(binary):
    """Rename editor open with typed text, window shrunk and grown: the text is still there."""
    run = Run(binary)
    try:
        run.settle()
        run.send("r")
        run.until(lambda s: s.has("Esc cancel"), "rename not open")
        run.send("zz")
        run.until(lambda s: s.has("smokeshipzz▏"), "typed text not shown")
        disk = saved(run)
        shrink(run)
        for key in ("x", "bs", "esc", "enter", "tab", PASTE_START + b"pp" + PASTE_END):
            press(run, key)
        back = grow(run, lambda s: s.has("smokeshipzz▏"), "typed text lost after growing")
        expect(back.has("Esc cancel"), "editor closed while too small")
        expect(saved(run) == disk, "a name was saved while too small: %r" % (saved(run),))
        run.send("enter")
        run.until(lambda s: panel(s) == "smokeshipzz", "enter after growing did not save the text")
        run.send("r")
        run.until(lambda s: s.has("Esc cancel"), "rename not reopened")
        quit_while_small(run, "q")
    finally:
        run.close()


def case_paste_modes(binary):
    """Bracketed paste is switched on at start and off at exit, and the markers' order is right."""
    run = Run(binary)
    try:
        run.settle()
        expect(run.out.count(PASTE_ON) == 1, "mode 2004 not switched on exactly once")
        expect(PASTE_OFF not in run.out, "mode 2004 switched off while running")
        run.send("q")
        restored(run, run.wait_exit(), 0)
        expect(run.out.count(PASTE_OFF) == 1, "mode 2004 not switched off exactly once")
        expect(run.out.index(PASTE_ON) < run.out.index(PASTE_OFF), "mode 2004 off before on")
    finally:
        run.close()


def case_paste_on_the_map(binary):
    """A paste on the map is not keys: nothing moves, opens, saves or quits."""
    run = Run(binary, blocked=True, names=FOUR)
    try:
        run.settle()
        start = panel(run.until(lambda s: panel(s) is not None, "no detail panel"))
        disk = saved(run)
        for text in (b"api\nquux", b"srjkhl\t\rq\x03"):
            shot = run.after(PASTE_START + text + PASTE_END)
            expect(panel(shot) == start, "a paste moved the selection to %r" % panel(shot))
            expect(not shot.has("sea ice follows") and not shot.has("Esc cancel"), "a paste opened a dialog")
            expect(run.child.poll() is None, "a paste ended the program")
        run.send("q")
        restored(run, run.wait_exit(), 0)
        expect(saved(run) == disk, "a paste saved something: %r" % (saved(run),))
    finally:
        run.close()


def case_paste_in_the_editor(binary):
    """In the rename editor a paste is inserted as text, newline dropped, capped at 40, saved on Enter."""
    run = Run(binary)
    try:
        run.settle()
        disk = saved(run)
        run.send("r")
        run.until(lambda s: s.has("Esc cancel"), "rename not open")
        # Split inside the text, as a slow link would. A pause inside a marker would be a lone
        # Esc, which the decoder flushes as the key.
        run.send(PASTE_START + b"api\nqu")
        run.pump(0.3)
        run.send(b"ux" + PASTE_END)
        run.until(lambda s: s.has("smokeshipapiquux▏"), "pasted text not inserted without its newline")
        expect(run.child.poll() is None, "the paste ended the program")
        expect(saved(run) == disk, "a paste saved before Enter: %r" % (saved(run),))
        run.send(PASTE_START + b"x" * 40 + PASTE_END)
        full = "smokeshipapiquux" + "x" * 24
        run.until(lambda s: s.has(full + "▏"), "paste not capped at 40 characters")
        expect(not run.shot().has(full + "x"), "a 41st character got in")
        run.send("enter")
        run.until(lambda s: panel(s) == full, "enter did not save the pasted name")
        expect(run.pump(2, lambda: full in stored(run, run.state, "names.json")), "names.json lacks the name")
        run.send("q")
        restored(run, run.wait_exit(), 0)
    finally:
        run.close()


CASES = [("arrow keys", case_arrows), ("ctrl-c from the editor and the fleet", case_ctrl_c),
         ("too small: map", case_small_map), ("too small: settings", case_small_settings),
         ("too small: rename", case_small_rename), ("paste mode on and off", case_paste_modes),
         ("paste on the map", case_paste_on_the_map), ("paste in the editor", case_paste_in_the_editor)]
