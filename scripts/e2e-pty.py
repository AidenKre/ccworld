#!/usr/bin/env python3
"""End-to-end test: runs the real ccworld binary in a real pseudo-terminal and reads its picture.

Usage: python3 -I scripts/e2e-pty.py <path-to-ccworld-binary>   (or `make e2e`)

Every case starts a fresh child on a pty this script opens, sends keys, resizes and signals,
and checks what it draws by playing the captured bytes through the strict Rust `Screen` model
(examples/screen-check.rs, built here next to the binary). Standard library only.
Set E2E_VERBOSE=1 to print the whole last screen of a failing case.

Must not touch: the real home directory, the real ~/.claude or the live terminal. Every run
gets a temporary HOME, CLAUDE_CONFIG_DIR and CCWORLD_STATE_DIR and an environment built from
scratch (no KITTY_* variables). Signals go to the child only, never to this process's group.
"""

import os
import signal
import subprocess
import sys
import time

# The script directory is not on the path under `python3 -I`; the helpers sit beside this file.
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from e2e_pty_cases import CASES as MORE_CASES
from e2e_pty_lib import (ENTER, REPO, ROOT, SYNC_END, VERBOSE, Fail, Run,
                         expect, panel, restored)

# ---- cases -----------------------------------------------------------------------------


def case_launch(binary):
    """First draw: ENTER, both names, strict model happy, modes on, cursor hidden."""
    run = Run(binary)
    try:
        shot = run.settle()
        expect(ENTER in run.out, "ENTER bytes missing from the output")
        want = "alt=1 cursor=0 modes=25=0,1004=1,1049=1,2026=0,2048=1"
        expect(shot.state == want, "state %r, want %r" % (shot.state, want))
        run.send("q")
        restored(run, run.wait_exit(), 0)
    finally:
        run.close()


def case_navigation(binary):
    """Every movement key is accepted, some move the selection, and Enter is safe."""
    run = Run(binary)
    try:
        run.settle()
        seen = {panel(run.shot())}
        for key in ("j", "k", "h", "l", "down", "up", "left", "right", "enter"):
            seen.add(panel(run.after(key)))
        expect(len(seen) > 1, "no movement key changed the selection: %r" % seen)
        run.send("q")
        restored(run, run.wait_exit(), 0)
    finally:
        run.close()


def case_tab(binary):
    """With two sessions waiting, Tab moves to the other and Shift-Tab back."""
    run = Run(binary, blocked=True)
    try:
        run.settle()
        start = panel(run.until(lambda s: panel(s) is not None, "no detail panel"))
        run.send("tab")
        run.until(lambda s: panel(s) not in (None, start), "Tab did not move the selection")
        run.send("btab")
        run.until(lambda s: panel(s) == start, "Shift-Tab did not move it back")
        run.send("q")
        restored(run, run.wait_exit(), 0)
    finally:
        run.close()


def case_settings(binary):
    """s opens settings, l changes and saves a value, Esc and s close, Ctrl-C ends."""
    run = Run(binary)
    try:
        run.settle()
        run.send("s")
        run.until(lambda s: s.has("sea ice follows"), "settings not open")
        run.send("l")
        changed = run.until(lambda s: s.has("5-hour limit"), "value did not change to 5-hour limit")
        expect(changed.verdict == "ok", changed.verdict)
        path = os.path.join(run.home, ".config", "ccworld", "settings.json")
        expect(run.pump(2, lambda: os.path.exists(path)), "settings file not written at " + path)
        run.send("esc")
        run.until(lambda s: not s.has("sea ice follows"), "esc did not close settings")
        run.send("s")
        run.until(lambda s: s.has("sea ice follows"), "settings not reopened")
        run.send("s")
        run.until(lambda s: not s.has("sea ice follows"), "s did not close settings")
        run.send("s")
        run.until(lambda s: s.has("sea ice follows"), "settings not reopened for ctrl-c")
        run.send("ctrlc")
        restored(run, run.wait_exit(), 0)
    finally:
        run.close()


def case_rename(binary):
    """r edits the name (typing, Backspace, Enter saves, Esc cancels); Ctrl-C cancels, then ends."""
    run = Run(binary)
    try:
        run.settle()
        editing = lambda s: s.has("Esc cancel")
        run.send("r")
        run.until(editing, "rename not open")
        run.send("zz")
        run.until(lambda s: s.has("smokeshipzz▏"), "typed text not shown")
        run.send("bs")
        run.until(lambda s: s.has("smokeshipz▏"), "backspace not applied")
        run.send("enter")
        run.until(lambda s: not editing(s) and panel(s) == "smokeshipz", "enter did not save the name")
        names = os.path.join(run.state, "names.json")
        saved = lambda: "smokeshipz" in open(names).read()
        expect(run.pump(2, saved), "names.json does not hold the new name")
        run.send("r")
        run.until(editing, "rename not reopened")
        run.send("qq")
        run.until(lambda s: s.has("smokeshipzqq▏"), "typed text not shown the second time")
        run.send("esc")
        run.until(lambda s: not editing(s) and panel(s) == "smokeshipz", "esc did not cancel rename")
        run.send("r")
        run.until(editing, "rename not reopened for ctrl-c")
        run.send("ctrlc")
        run.until(lambda s: not editing(s), "ctrl-c did not cancel rename")
        expect(run.child.poll() is None, "ctrl-c in rename ended the program")
        run.send("ctrlc")
        restored(run, run.wait_exit(), 0)
    finally:
        run.close()


def case_quit_keys(binary):
    """q and Ctrl-C from the fleet each end the program with the terminal restored."""
    for key in ("q", "ctrlc"):
        run = Run(binary)
        try:
            run.settle()
            run.send(key)
            restored(run, run.wait_exit(), 0)
        finally:
            run.close()


def case_signals(binary):
    """SIGTERM, SIGHUP and SIGQUIT end the child as that signal, after restoring the terminal."""
    for sig in (signal.SIGTERM, signal.SIGHUP, signal.SIGQUIT):
        run = Run(binary)
        try:
            run.settle()
            os.kill(run.child.pid, sig)
            restored(run, run.wait_exit(), -sig)
        finally:
            run.close()


def case_closed_stdin(binary):
    """Hanging up the input ends the program, with the screen restored."""
    run = Run(binary, stdin_pty=True)
    try:
        run.settle()
        os.close(run.in_master)
        run.in_master = None
        # Closing a pty master hangs up its slave: SIGHUP, ended as SIGHUP after restoring.
        restored(run, run.wait_exit(), -signal.SIGHUP)
    finally:
        run.close()


def case_resize(binary):
    """136x40, 272x80, too small and back: each size redraws a valid picture of its own."""
    run = Run(binary)
    try:
        run.settle()        # (rows, cols, what that size must show)
        steps = ((40, 136, "╭─ "), (80, 272, "╭─ "), (6, 20, "window too small"),
                 (2, 10, "window too"), (40, 136, "╭─ "))
        for rows, cols, want in steps:
            run.resize(rows, cols)
            shot = run.until(lambda s: s.has(want), "%r not drawn at %dx%d" % (want, cols, rows))
            expect(shot.verdict == "ok", "at %dx%d: %s" % (cols, rows, shot.verdict))
            expect(len(shot.rows) == rows, "picture has %d rows at %dx%d" % (len(shot.rows), cols, rows))
        run.send("q")
        restored(run, run.wait_exit(), 0)
    finally:
        run.close()


def case_focus(binary):
    """Focus in and out reports are taken quietly: the picture goes on, valid."""
    run = Run(binary)
    try:
        run.settle()
        for key in ("focus_out", "focus_in", "focus_out", "focus_in"):
            run.after(key)
        expect(run.child.poll() is None, "child ended on a focus report")
        run.send("q")
        restored(run, run.wait_exit(), 0)
    finally:
        run.close()


def case_alive(binary):
    """Frames keep coming at about the 5 fps tick and the picture changes between them."""
    run = Run(binary)
    try:
        first = run.settle()
        # Three one-second windows, each judged alone, so a stall in the middle shows.
        counts = []
        for _ in range(3):
            mark = run.out.count(SYNC_END)
            run.pump(1.0)
            counts.append(run.out.count(SYNC_END) - mark)
        # 5 fps is 5 a second; the window is wide for a loaded machine.
        expect(all(1 <= c <= 12 for c in counts), "frames per second %r, want 1..12 each" % counts)
        moved = run.until(lambda s: s.rows != first.rows, "picture never changed", timeout=6)
        expect(moved.verdict == "ok", moved.verdict)
        run.send("q")
        restored(run, run.wait_exit(), 0)
    finally:
        run.close()


CASES = [("launch and first draw", case_launch), ("movement keys", case_navigation), ("tab and shift-tab", case_tab),
         ("settings", case_settings), ("rename", case_rename), ("q and ctrl-c quit", case_quit_keys),
         ("SIGTERM, SIGHUP, SIGQUIT", case_signals), ("closed stdin", case_closed_stdin),
         ("resizes", case_resize), ("focus reports", case_focus), ("frames stay alive", case_alive)]


def build_checker():
    """Builds the Rust screen checker; returns its path."""
    cmd = ["cargo", "build", "--release", "--locked", "--example", "screen-check"]
    res = subprocess.run(cmd, cwd=REPO, capture_output=True, text=True)
    if res.returncode != 0:
        print("e2e: cannot build screen-check:\n" + res.stderr[-800:])
        return None
    return os.path.join(REPO, "target", "release", "examples", "screen-check")


def main():
    """Runs every case; exit 0 with one line per case, or 1 with one summary line per failure."""
    if len(sys.argv) != 2 or not os.access(sys.argv[1], os.X_OK):
        print("usage: e2e-pty.py <ccworld binary>", file=sys.stderr)
        return 2
    binary = os.path.abspath(sys.argv[1])
    ROOT["checker"] = build_checker()
    if ROOT["checker"] is None:
        return 1
    failed = 0
    cases = CASES + MORE_CASES
    for name, fn in cases:
        start = time.monotonic()
        try:
            fn(binary)
            print("e2e: ok   %s (%.1f s)" % (name, time.monotonic() - start))
        except Fail as e:
            failed += 1
            print("e2e: FAIL %s: %s" % (name, e))
            rows = e.rows if VERBOSE else e.rows[:10]
            for row in rows:
                print("  " + row)
    if failed:
        return 1
    print("e2e: %d cases passed" % len(cases))
    return 0


if __name__ == "__main__":
    sys.exit(main())
