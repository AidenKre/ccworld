"""Helpers for the pty end-to-end cases: one child on a pseudo-terminal, the strict screen model.

Used by e2e-pty.py and e2e_pty_cases.py. Standard library only. Must not touch the real home
directory, the real ~/.claude or the live terminal: every Run gets a temporary HOME,
CLAUDE_CONFIG_DIR and CCWORLD_STATE_DIR and an environment built from scratch (no KITTY_*
variables). Signals go to the child only, never to this process's group.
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
import tempfile
import termios
import time

# Copied from crates/term/src/tty.rs; crates/term/tests/e2e_ending.rs fails when these differ.
LEAVE = b"\x1b[?2026l\x1b[?1000l\x1b[?1006l\x1b[<u\x1b[?2048l\x1b[?2004l\x1b[?1004l\x1b[?25h\x1b[?1049l\x1b[0m"
UNMARK = b"\x1b]1337;SetUserVar=ccworld\x07"
ENTER = b"\x1b[?1049h\x1b[?25l\x1b[?1004h\x1b[?2004h\x1b[?2048h\x1b[H\x1b[2J"
# The last bytes a run writes; every look at how a run ends goes through this.
ENDING = LEAVE + UNMARK
# The text-size probe asks for the cursor position; a terminal without text sizing answers
# the same column every time.
CURSOR_ASK = b"\x1b[6n"
CURSOR_ANSWER = b"\x1b[1;1R"
SYNC_END = b"\x1b[?2026l"
PASTE_ON = b"\x1b[?2004h"
PASTE_OFF = b"\x1b[?2004l"
PASTE_START = b"\x1b[200~"
PASTE_END = b"\x1b[201~"
NAMES = ("smokeship", "northwind")
VERBOSE = bool(os.environ.get("E2E_VERBOSE"))
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ROOT = {"checker": None}
KEYS = {"up": b"\x1b[A", "down": b"\x1b[B", "right": b"\x1b[C", "left": b"\x1b[D",
        "tab": b"\t", "btab": b"\x1b[Z", "enter": b"\r", "esc": b"\x1b", "bs": b"\x7f",
        "ss3_up": b"\x1bOA", "ss3_down": b"\x1bOB", "ss3_right": b"\x1bOC",
        "ss3_left": b"\x1bOD", "ctrlc": b"\x03", "focus_in": b"\x1b[I", "focus_out": b"\x1b[O"}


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

    def __init__(self, binary, rows=45, cols=150, stdin_pty=False, blocked=False, names=NAMES):
        self.out = b""
        self.names = names
        self.sizes = [(cols, rows, 0)]
        self.tmp = tempfile.mkdtemp(prefix="ccworld-e2e-")
        self.sleepers = [subprocess.Popen(["sleep", "60"]) for _ in names]
        self.home = os.path.join(self.tmp, "home")
        self.config = os.path.join(self.home, ".claude")
        self.state = os.path.join(self.tmp, "state")
        os.makedirs(os.path.join(self.config, "sessions"))
        now = int(time.time() * 1000)
        for i, (name, proc) in enumerate(zip(names, self.sleepers)):
            session = {"pid": proc.pid, "sessionId": "e2e-000%d" % i, "cwd": "/srv/" + name,
                       "name": name, "status": "idle", "startedAt": now, "statusUpdatedAt": now}
            with open(os.path.join(self.config, "sessions", "%d.json" % proc.pid), "w") as f:
                json.dump(session, f)
        if blocked:
            # A permission prompt per session puts both in the Tab queue.
            # The program refuses a state directory other users can read, so make it private first.
            events = os.path.join(self.state, "events")
            os.mkdir(self.state, 0o700)
            os.mkdir(events, 0o700)
            for i in range(len(names)):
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
        try:
            os.write(self.in_master if self.in_master is not None else self.master, data)
        except OSError as e:
            raise Fail("cannot write to the terminal, the child is gone: %s" % e)

    def pump(self, seconds, until=None):
        """Reads output (answering cursor reports) until `until()` holds or time is up."""
        end = time.monotonic() + seconds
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
        # program has left (ENDING is its last word).
        data = self.out
        if not data.endswith(ENDING):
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
        raise Fail("%s within %.0f s" % (why, timeout), ["row: " + r[:150] for r in words])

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
        shot = self.until(lambda s: all(s.has(n) for n in self.names), "names not drawn")
        expect(shot.verdict == "ok", shot.verdict)
        return shot

    def wait_exit(self, seconds=3):
        """Returns the exit code, or raises Fail when the child outlives `seconds`."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            code = self.child.poll()
            if code is not None:
                self.pump(0.2)
                return code
            self.pump(0.05)
        raise Fail("child still running after %.1f s" % seconds)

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
    expect(run.out.endswith(ENDING), "output does not end with LEAVE, UNMARK: %r" % run.out[-70:])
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
