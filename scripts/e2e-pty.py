#!/usr/bin/env python3
"""End-to-end test: runs the real ccworld binary in a real pseudo-terminal and reads its picture.

Usage: python3 -I scripts/e2e-pty.py <path-to-ccworld-binary>   (or `make e2e`)

Every case starts a fresh child on a pty this script opens, sends keys, resizes and signals,
and checks what it draws by playing the captured bytes through the strict Rust `Screen` model
(examples/screen-check.rs, built here next to the binary). Standard library only.
Set E2E_VERBOSE=1 to print the whole last screen of a failing case.
Set E2E_SLOW=<n> (default 1) on a slow machine to stretch every wait by n; values below 1,
or not a number, leave the waits as they are. The screen model (examples/screen-check.rs)
has no waits of its own.

Must not touch: the real home directory, the real ~/.claude or the live terminal. Every run
gets a temporary HOME, CLAUDE_CONFIG_DIR and CCWORLD_STATE_DIR and an environment built from
scratch (no KITTY_* variables). Signals go to the child only, never to this process's group.
"""

import fcntl
import json
import os
import pty
import re
import select
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time

# Copied from crates/term/src/tty.rs (ENTER, LEAVE).
LEAVE = b"\x1b[?2026l\x1b[?2048l\x1b[?1004l\x1b[?25h\x1b[?1049l\x1b[0m"
ENTER = b"\x1b[?1049h\x1b[?25l\x1b[?1004h\x1b[?2048h\x1b[H\x1b[2J"
# The text-size probe asks for the cursor position; a terminal without text sizing answers
# the same column every time.
CURSOR_ASK = b"\x1b[6n"
CURSOR_ANSWER = b"\x1b[1;1R"
SYNC_END = b"\x1b[?2026l"
NAMES = ("smokeship", "northwind")
VERBOSE = bool(os.environ.get("E2E_VERBOSE"))


def slow_factor(text):
    """The wait multiplier from E2E_SLOW: finite and at least 1, so no wait gets shorter or endless."""
    try:
        value = float(text or 1)
    except ValueError:
        return 1.0
    return value if 1 <= value < float("inf") else 1.0


SLOW = slow_factor(os.environ.get("E2E_SLOW"))
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ROOT = {"checker": None}
KEYS = {"up": b"\x1b[A", "down": b"\x1b[B", "right": b"\x1b[C", "left": b"\x1b[D",
        "tab": b"\t", "btab": b"\x1b[Z", "enter": b"\r", "esc": b"\x1b", "bs": b"\x7f",
        "ctrlc": b"\x03", "focus_in": b"\x1b[I", "focus_out": b"\x1b[O"}


class Fail(Exception):
    """One failed check: the reason, and the rows worth showing (at most 10 are printed)."""

    def __init__(self, reason, rows=()):
        super().__init__(reason)
        self.rows = list(rows)


class Shot:
    """What the strict model says about the bytes so far: verdict, modes and the rows."""

    def __init__(self, text):
        lines = text.split("\n")
        self.verdict = lines[0]
        self.state = lines[1] if len(lines) > 1 else ""
        self.rows = [ln.split(": ", 1)[1] if ": " in ln else "" for ln in lines[2:] if ln.startswith("row ")]

    def has(self, word):
        return any(word in row for row in self.rows)


class Run:
    """One child on a pty, with its temp dirs and `sleep` children standing in for Claude."""

    def __init__(self, binary, rows=45, cols=150, stdin_pty=False, blocked=False):
        self.out = b""
        self.sizes = [(cols, rows, 0)]
        self.tmp = tempfile.mkdtemp(prefix="ccworld-e2e-")
        self.sleepers = [subprocess.Popen(["sleep", "60"]) for _ in NAMES]
        self.home = os.path.join(self.tmp, "home")
        self.config = os.path.join(self.home, ".claude")
        self.state = os.path.join(self.tmp, "state")
        os.makedirs(os.path.join(self.config, "sessions"))
        now = int(time.time() * 1000)
        for i, (name, proc) in enumerate(zip(NAMES, self.sleepers)):
            session = {"pid": proc.pid, "sessionId": "e2e-000%d" % i, "cwd": "/srv/" + name,
                       "name": name, "status": "idle", "startedAt": now, "statusUpdatedAt": now}
            with open(os.path.join(self.config, "sessions", "%d.json" % proc.pid), "w") as f:
                json.dump(session, f)
        if blocked:
            # A permission prompt per session puts both in the Tab queue.
            events = os.path.join(self.state, "events")
            os.makedirs(events, mode=0o700)
            for i in range(len(NAMES)):
                line = {"v": 1, "ts": now, "event": "Notification", "session": "e2e-000%d" % i,
                        "note": "permission_prompt"}
                with open(os.path.join(events, "e2e-000%d.jsonl" % i), "w") as f:
                    f.write(json.dumps(line) + "\n")
        env = {"HOME": self.home, "CLAUDE_CONFIG_DIR": self.config, "CCWORLD_STATE_DIR": self.state,
               "PATH": os.environ.get("PATH", "/usr/bin:/bin"), "TERM": "xterm-256color"}
        self.master, self.slave = pty.openpty()
        self.set_size(rows, cols)
        self.termios_before = termios.tcgetattr(self.master)
        # With `stdin_pty` the child's stdin is a second pty whose master is closed on demand.
        self.in_master, self.in_slave = pty.openpty() if stdin_pty else (None, None)
        if stdin_pty:
            fcntl.ioctl(self.in_master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))

        def own_tty():
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)

        self.child = subprocess.Popen(
            [binary], stdin=self.in_slave if stdin_pty else self.slave, stdout=self.slave,
            stderr=self.slave, env=env, cwd=self.tmp, start_new_session=True, preexec_fn=own_tty)

    def set_size(self, rows, cols):
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))

    def resize(self, rows, cols):
        """Resizes the pty, signals the child alone, and sends the mode-2048 report (the app reads
        its size from that report; SIGWINCH alone changes nothing)."""
        self.pump(0.05)
        self.sizes.append((cols, rows, len(self.out)))
        self.set_size(rows, cols)
        os.kill(self.child.pid, signal.SIGWINCH)
        self.send(b"\x1b[48;%d;%d;0;0t" % (rows, cols))

    def send(self, data):
        if isinstance(data, str):
            data = KEYS.get(data) or data.encode()
        os.write(self.in_master if self.in_master is not None else self.master, data)

    def pump(self, seconds, until=None):
        """Reads output (answering cursor reports) until `until()` holds or time is up."""
        end = time.monotonic() + seconds * SLOW
        while time.monotonic() < end:
            if until is not None and until():
                return True
            ready, _, _ = select.select([self.master], [], [], 0.02)
            if not ready:
                continue
            try:
                data = os.read(self.master, 65536)
            except OSError:
                return until is not None and until()
            self.out += data
            for _ in range(data.count(CURSOR_ASK)):
                self.send(CURSOR_ANSWER)
        return until is not None and until()

    def shot(self):
        """Plays everything captured so far through the Rust screen model."""
        path = os.path.join(self.tmp, "capture.bin")
        # A read can end inside a frame: play only up to the last whole one, unless the
        # program has left (LEAVE is its last word).
        data = self.out
        if not data.endswith(LEAVE):
            data = data[:data.rfind(SYNC_END) + len(SYNC_END)] if SYNC_END in data else b""
        with open(path, "wb") as f:
            f.write(data)
        sizes = ["%dx%d@%d" % s for s in self.sizes]
        cols, rows, _ = self.sizes[-1]
        want = ",".join(str(i) for i in range(rows))
        res = subprocess.run([ROOT["checker"], path] + sizes + ["--rows", want],
                             capture_output=True, text=True)
        if res.returncode != 0:
            raise Fail("screen-check failed: " + res.stderr.strip())
        return Shot(res.stdout.rstrip("\n"))

    def until(self, pred, why, timeout=4):
        """Waits until `pred(shot)` holds on the picture; Fail with `why` and the rows otherwise."""
        last = [None]

        def check():
            seen = len(self.out)
            if last[0] is not None and last[0][0] == seen:
                return False
            last[0] = (seen, self.shot())
            return pred(last[0][1])

        if self.pump(timeout, check):
            return last[0][1]
        shot = last[0][1] if last[0] else self.shot()
        words = [r.strip() for r in shot.rows if re.search(r"[A-Za-z]{3,}", r)]
        raise Fail("%s within %.0f s" % (why, timeout * SLOW), ["row: " + r[:150] for r in words])

    def after(self, key):
        """Sends `key`, waits for two whole frames (the first may have been in flight), and
        returns the picture they leave."""
        n = len(self.out)
        self.send(key)
        expect(self.pump(3, lambda: self.out.count(SYNC_END, n) >= 2), "no frames after %r" % key)
        shot = self.shot()
        expect(shot.verdict == "ok", "after %r: %s" % (key, shot.verdict))
        return shot

    def settle(self):
        """Waits for the first full picture, with a clean model verdict."""
        shot = self.until(lambda s: s.has(NAMES[0]) and s.has(NAMES[1]), "names not drawn")
        expect(shot.verdict == "ok", shot.verdict)
        return shot

    def wait_exit(self, seconds=3):
        """Returns the exit code, or raises Fail when the child outlives `seconds`."""
        end = time.monotonic() + seconds * SLOW
        while time.monotonic() < end:
            code = self.child.poll()
            if code is not None:
                self.pump(0.2)
                return code
            self.pump(0.05)
        raise Fail("child still running after %.1f s" % (seconds * SLOW))

    def close(self):
        if self.child.poll() is None:
            try:
                os.killpg(self.child.pid, signal.SIGKILL)
            except OSError:
                pass
        # macOS holds an exiting tty writer until its output is read, so keep reading.
        self.pump(5, lambda: self.child.poll() is not None)
        self.child.wait()
        for proc in self.sleepers:
            proc.kill()
            proc.wait()
        for fd in (self.master, self.slave, self.in_master, self.in_slave):
            if fd is not None:
                try:
                    os.close(fd)
                except OSError:
                    pass
        shutil.rmtree(self.tmp, ignore_errors=True)


def expect(cond, reason, rows=()):
    """Raises Fail with `reason` unless `cond` holds."""
    if not cond:
        raise Fail(reason, rows)


def restored(run, code, want_code):
    """The child ended as `want_code` and left the terminal as found."""
    expect(code == want_code, "exit code %r, want %r" % (code, want_code))
    expect(run.out.endswith(LEAVE), "output does not end with LEAVE: %r" % run.out[-40:])
    expect(run.termios_before == termios.tcgetattr(run.master), "termios differs after exit")
    shot = run.shot()
    expect(shot.verdict == "ok", shot.verdict)
    want = "alt=0 cursor=1 modes=25=1,1004=0,1049=0,2026=0,2048=0"
    expect(shot.state == want, "terminal left as %r, want %r" % (shot.state, want))


def panel(shot):
    """The name on the detail panel's title line: the selected session."""
    for row in shot.rows:
        m = re.search(r"╭─ (\S+) ─", row)
        if m:
            return m.group(1)
    return None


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
    for name, fn in CASES:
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
    print("e2e: %d cases passed" % len(CASES))
    return 0


if __name__ == "__main__":
    sys.exit(main())
