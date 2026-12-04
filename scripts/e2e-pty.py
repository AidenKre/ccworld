#!/usr/bin/env python3
"""End-to-end smoke test: runs the real ccworld binary in a real pseudo-terminal.

Usage: python3 -I scripts/e2e-pty.py <path-to-ccworld-binary>

It draws a session, sends keys, and checks that the binary exits cleanly and leaves the
terminal exactly as it found it. Standard library only.

Must not touch: the real home directory or the live terminal. Every run gets a temporary
HOME built here and an environment built from scratch (no KITTY_* variables); the child
runs on a pty this script opens, never on the caller's terminal.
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
NAME = b"smokeship"
# Label chars sit on their own backgrounds, so colour changes split a name in the raw bytes.
CSI = re.compile(rb"\x1b\[[0-9;:?]*[A-Za-z]")


def text_of(out):
    """The output with its CSI sequences taken out, so words drawn cell by cell read whole."""
    return CSI.sub(b"", out)


class Fail(Exception):
    """One failed check, with the one-line reason."""


class Run:
    """One child on a pty, with its temp HOME and a `sleep` child standing in for Claude."""

    def __init__(self, binary, rows=45, cols=150, stdin_pty=False):
        self.out = b""
        self.tmp = tempfile.mkdtemp(prefix="ccworld-e2e-")
        self.sleeper = subprocess.Popen(["sleep", "30"])
        home = os.path.join(self.tmp, "home")
        sessions = os.path.join(home, ".claude", "sessions")
        os.makedirs(sessions)
        # The reader drops a pid whose process started more than a few seconds from startedAt.
        now = int(time.time() * 1000)
        session = {
            "pid": self.sleeper.pid,
            "sessionId": "e2e-0001",
            "cwd": "/srv/" + NAME.decode(),
            "name": NAME.decode(),
            "status": "idle",
            "startedAt": now,
            "statusUpdatedAt": now,
        }
        with open(os.path.join(sessions, "%d.json" % self.sleeper.pid), "w") as f:
            json.dump(session, f)
        env = {"HOME": home, "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
               "TERM": "xterm-256color"}
        self.master, self.slave = pty.openpty()
        self.set_size(rows, cols)
        self.slave_before = termios.tcgetattr(self.master)
        # With `stdin_pty` the child's stdin is a second pty whose master is closed on demand.
        self.in_master, self.in_slave = pty.openpty() if stdin_pty else (None, None)
        stdin_fd = self.in_slave if stdin_pty else self.slave
        if stdin_pty:
            # The window is only big enough for the picture when stdin's terminal says so.
            fcntl.ioctl(self.in_master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))

        def own_tty():
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)

        self.child = subprocess.Popen(
            [binary], stdin=stdin_fd, stdout=self.slave, stderr=self.slave, env=env,
            cwd=self.tmp, start_new_session=True, preexec_fn=own_tty)

    def set_size(self, rows, cols):
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))

    def send(self, data):
        os.write(self.in_master if self.in_master is not None else self.master, data)

    def pump(self, seconds, until=None):
        """Reads output (answering cursor reports) until `until(out)` holds or time is up."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if until is not None and until(self.out):
                return True
            ready, _, _ = select.select([self.master], [], [], 0.05)
            if not ready:
                continue
            try:
                data = os.read(self.master, 65536)
            except OSError:
                return until is not None and until(self.out)
            self.out += data
            for _ in range(data.count(CURSOR_ASK)):
                self.send(CURSOR_ANSWER)
        return until is not None and until(self.out)

    def wait_exit(self, seconds):
        """Returns the exit code, or raises Fail when the child outlives `seconds`."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            code = self.child.poll()
            if code is not None:
                self.pump(0.2)
                return code
            self.pump(0.05)
        raise Fail("child still running after %.1f s" % seconds)

    def termios_now(self):
        # The master: the slave is hung up once its session leader, the child, has exited.
        return termios.tcgetattr(self.master)

    def close(self):
        for proc in (self.child, self.sleeper):
            if proc.poll() is None:
                try:
                    if proc is self.child:
                        os.killpg(proc.pid, signal.SIGKILL)
                    else:
                        proc.kill()
                except OSError:
                    pass
            proc.wait()
        for fd in (self.master, self.slave, self.in_master, self.in_slave):
            if fd is not None:
                try:
                    os.close(fd)
                except OSError:
                    pass
        shutil.rmtree(self.tmp, ignore_errors=True)


def expect(cond, reason):
    """Raises Fail with `reason` unless `cond` holds."""
    if not cond:
        raise Fail(reason)


def check_main(binary):
    """Draw, keys, exit code, restore (the `q` hang of PR 13 shows here as a timeout)."""
    run = Run(binary)
    try:
        expect(run.pump(3, lambda o: NAME in text_of(o)), "session name not drawn within 3 s")
        expect(ENTER in run.out, "ENTER bytes missing from the output")
        run.send(b"j")
        run.pump(0.2)
        run.send(b"\t")
        run.pump(0.2)
        run.send(b"q")
        code = run.wait_exit(1)
        expect(code == 0, "exit code %r after q, want 0" % code)
        expect(run.out.endswith(LEAVE), "output does not end with LEAVE")
        expect(run.termios_now() == run.slave_before, "termios differs after exit")
    finally:
        run.close()


def check_resize(binary):
    """A mid-run resize redraws; q still exits 0 and restores."""
    run = Run(binary)
    try:
        expect(run.pump(3, lambda o: NAME in text_of(o)), "session name not drawn within 3 s")
        before = len(run.out)
        run.set_size(40, 120)
        os.killpg(run.child.pid, signal.SIGWINCH)
        run.send(b"\x1b[48;40;120;0;0t")
        expect(run.pump(2, lambda o: len(o) > before), "no redraw after resize")
        run.send(b"q")
        code = run.wait_exit(1)
        expect(code == 0, "exit code %r after resize and q, want 0" % code)
        expect(run.out.endswith(LEAVE), "output does not end with LEAVE after resize")
        expect(run.termios_now() == run.slave_before, "termios differs after resize run")
    finally:
        run.close()


def check_closed_stdin(binary):
    """Hanging up the input ends the program, with the screen restored."""
    run = Run(binary, stdin_pty=True)
    try:
        expect(run.pump(3, lambda o: NAME in text_of(o)), "session name not drawn within 3 s")
        os.close(run.in_master)
        run.in_master = None
        code = run.wait_exit(2)
        # Closing a pty master hangs up its slave: SIGHUP, which the app answers by ending as
        # SIGHUP (returncode -1) after restoring the screen; an input error would exit 1.
        expect(code == -1, "exit code %r after stdin closed, want -1 (killed by SIGHUP)" % code)
        expect(run.out.endswith(LEAVE), "output does not end with LEAVE after stdin closed")
    finally:
        run.close()


def main():
    """Runs every check; exit 0 and one summary line, or 1 and one line per failure."""
    if len(sys.argv) != 2 or not os.access(sys.argv[1], os.X_OK):
        print("usage: e2e-pty.py <ccworld binary>", file=sys.stderr)
        return 2
    binary = os.path.abspath(sys.argv[1])
    checks = [("draw, keys, exit, restore", check_main), ("resize", check_resize),
              ("closed stdin", check_closed_stdin)]
    failed = 0
    for name, fn in checks:
        try:
            fn(binary)
        except Fail as e:
            failed += 1
            print("e2e: FAIL %s: %s" % (name, e))
    if failed:
        return 1
    print("e2e: %d checks passed" % len(checks))
    return 0


if __name__ == "__main__":
    sys.exit(main())
