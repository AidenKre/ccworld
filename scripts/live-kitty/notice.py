"""Sends one OSC 99 notification the way ccworld does and records whether its click returns.

Run by scripts/live-kitty.sh inside a window of the throwaway kitty. Usage:
notice.py OUTFILE WAIT_SECONDS. Creates OUTFILE.sent once the notice is written, then writes
`click same_id=yes|no` or `timeout` to OUTFILE. Records no title, body or id text.
"""
import os
import select
import sys
import termios
import time
import tty


def notice_bytes(nid):
    """The title and body chunks, in the format of crates/term/src/notify.rs."""
    return (
        "\x1b]99;i=%s:d=0:p=title:a=-focus,report:o=unfocused:s=c2lsZW50;Live check\x1b\\"
        "\x1b]99;i=%s:d=1:p=body;click this notice\x1b\\" % (nid, nid)
    ).encode()


def wait_for_report(fd, nid, deadline):
    """Reads until a report for any id arrives; returns `click same_id=..` or `timeout`."""
    buf = b""
    while time.monotonic() < deadline:
        ready, _, _ = select.select([fd], [], [], 0.2)
        if not ready:
            continue
        chunk = os.read(fd, 256)
        if not chunk:
            break
        buf += chunk
        if b"\x1b]99;i=" in buf:
            return "click same_id=%s" % ("yes" if ("i=" + nid + ";").encode() in buf else "no")
    return "timeout"


def main(outfile, wait_s):
    """Sends the notice, then waits for the click report."""
    nid = "live%d" % os.getpid()
    fd = sys.stdin.fileno()
    saved = termios.tcgetattr(fd)
    tty.setraw(fd)
    try:
        os.write(sys.stdout.fileno(), notice_bytes(nid))
        open(outfile + ".sent", "w").close()
        verdict = wait_for_report(fd, nid, time.monotonic() + wait_s)
    finally:
        termios.tcsetattr(fd, termios.TCSADRAIN, saved)
    with open(outfile + ".part", "w") as f:
        f.write(verdict + "\n")
    os.replace(outfile + ".part", outfile)


if __name__ == "__main__":
    main(sys.argv[1], float(sys.argv[2]))
