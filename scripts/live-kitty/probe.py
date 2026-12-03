"""Runs ccworld's OSC 66 text-size probe in this terminal and records the three reports.

Run by scripts/live-kitty.sh inside a window of the throwaway kitty. Usage: probe.py OUTFILE.
Writes `replies=N cols=a,b,c supported=yes|no` to OUTFILE. Knows nothing of ccworld's code
beyond the probe bytes it repeats.
"""
import os
import re
import select
import sys
import termios
import time
import tty

# Same bytes as crates/term/src/textsize.rs PROBE.
PROBE = b"\r\x1b[6n\x1b]66;w=2; \x07\x1b[6n\x1b]66;s=2; \x07\x1b[6n"
REPORT = re.compile(rb"\x1b\[(\d+);(\d+)R")
WAIT_S = 3.0


def read_reports(fd, deadline):
    """Reads until three cursor reports have arrived or the deadline passes."""
    buf = b""
    while time.monotonic() < deadline and len(REPORT.findall(buf)) < 3:
        ready, _, _ = select.select([fd], [], [], 0.2)
        if ready:
            chunk = os.read(fd, 256)
            if not chunk:
                break
            buf += chunk
    return [int(m[1]) for m in REPORT.findall(buf)]


def main(outfile):
    """Writes the probe, reads the reports and records the verdict."""
    fd = sys.stdin.fileno()
    saved = termios.tcgetattr(fd)
    tty.setraw(fd)
    try:
        os.write(sys.stdout.fileno(), PROBE)
        cols = read_reports(fd, time.monotonic() + WAIT_S)
    finally:
        termios.tcsetattr(fd, termios.TCSADRAIN, saved)
    supported = len(cols) == 3 and cols[1] + 2 == cols[2]
    line = "replies=%d cols=%s supported=%s\n" % (
        len(cols),
        ",".join(str(c) for c in cols),
        "yes" if supported else "no",
    )
    with open(outfile + ".part", "w") as f:
        f.write(line)
    os.replace(outfile + ".part", outfile)


if __name__ == "__main__":
    main(sys.argv[1])
