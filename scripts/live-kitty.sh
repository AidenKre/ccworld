#!/usr/bin/env bash
# Checks the kitty facts ccworld rests on against a SECOND, throwaway kitty and prints a
# pass/fail table. The owner runs it by hand; it is not CI and not part of any make target.
#
#   scripts/live-kitty.sh [--keep]
#
# It opens one extra kitty window (after asking), on its own socket in a private temp
# directory, with no config file. It never signals, reloads or sends a command to the kitty
# it was started from: every `kitten @` call names the second instance's socket, and only the
# pid it started is killed. --keep leaves that instance open.
#
# Environment (for tests and odd installs): LIVE_KITTY_KITTY and LIVE_KITTY_KITTEN name the
# binaries, LIVE_KITTY_CCWORLD the ccworld binary, LIVE_KITTY_SECONDS and LIVE_KITTY_STEP the
# sampling run (60 and 5), LIVE_KITTY_CLICK_S the wait for a click (30) and LIVE_KITTY_WAIT_S
# the wait for the instance (5).
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
helpers=$here/live-kitty
keep=0
case ${1:-} in
  "") ;;
  --keep) keep=1 ;;
  *) echo "usage: scripts/live-kitty.sh [--keep]" >&2; exit 2 ;;
esac

KITTY=${LIVE_KITTY_KITTY:-}
[ -n "$KITTY" ] || KITTY=$(command -v kitty || true)
[ -n "$KITTY" ] || { [ -x /Applications/kitty.app/Contents/MacOS/kitty ] && KITTY=/Applications/kitty.app/Contents/MacOS/kitty; }
KITTEN=${LIVE_KITTY_KITTEN:-}
[ -n "$KITTEN" ] || KITTEN=$(command -v kitten || true)
[ -n "$KITTEN" ] || { [ -n "$KITTY" ] && [ -x "$(dirname "$KITTY")/kitten" ] && KITTEN=$(dirname "$KITTY")/kitten; }
if [ -z "$KITTY" ] || [ -z "$KITTEN" ]; then
  echo "live-kitty: kitty and kitten were not found" >&2
  exit 1
fi
CCW=${LIVE_KITTY_CCWORLD:-}
if [ -z "$CCW" ]; then
  for c in "$here/../target/release/ccworld" "$here/../target/debug/ccworld"; do
    if [ -x "$c" ]; then CCW=$c; break; fi
  done
fi
PY=$(command -v python3 || true)
[ -n "$PY" ] || { echo "live-kitty: python3 was not found" >&2; exit 1; }
SECS=${LIVE_KITTY_SECONDS:-60}
STEP=${LIVE_KITTY_STEP:-5}
CLICK_S=${LIVE_KITTY_CLICK_S:-30}
WAIT_S=${LIVE_KITTY_WAIT_S:-5}

printf 'Open a second kitty window for the checks? [y/N] ' >&2
answer=
read -r answer || true
[ "$answer" = y ] || exit 0

tmp=$(mktemp -d "${TMPDIR:-/tmp}/lk.XXXXXX")
# A unix socket path must fit in sockaddr_un (104 bytes on macOS).
if [ ${#tmp} -gt 80 ]; then
  rmdir "$tmp"
  tmp=$(mktemp -d /tmp/lk.XXXXXX)
fi
SOCK=$tmp/k.sock
mkdir -p "$tmp/cache" "$tmp/work" "$tmp/fakehome/.claude/sessions" "$tmp/config"
started=

cleanup() {
  if [ "$keep" -eq 1 ] && [ -n "$started" ]; then
    echo "live-kitty: second instance left running (pid $started, socket $SOCK); close it yourself" >&2
    return
  fi
  if [ -n "$started" ] && [ "$started" != "${KITTY_PID:-}" ]; then
    kill "$started" 2>/dev/null || true
    for _ in 1 2 3 4 5 6 7 8 9 10; do
      kill -0 "$started" 2>/dev/null || break
      sleep 0.3
    done
    if kill -0 "$started" 2>/dev/null; then kill -9 "$started" 2>/dev/null || true; fi
  fi
  rm -rf "$tmp"
}
trap cleanup EXIT
trap 'exit 130' INT TERM HUP

# Runs "$@" for at most $1 seconds; 124 when it had to be killed.
with_timeout() {
  local secs=$1 rc=0 p w
  shift
  "$@" &
  p=$!
  ( sleep "$secs"; kill "$p" 2>/dev/null ) >/dev/null 2>&1 &
  w=$!
  wait "$p" || rc=$?
  kill "$w" 2>/dev/null || true
  wait "$w" 2>/dev/null || true
  if [ "$rc" -eq 143 ] || [ "$rc" -eq 137 ]; then rc=124; fi
  return "$rc"
}

kc() { env -u KITTY_LISTEN_ON -u KITTY_WINDOW_ID -u KITTY_PUBLIC_KEY "$KITTEN" @ --to "unix:$SOCK" "$@"; }
kct() { with_timeout 5 kc "$@"; }

rows=()
# Adds a table row; the detail keeps letters, digits and a few signs, so no path, id or
# window text can get through.
add() {
  local detail
  detail=$(printf '%s' "$3" | tr -cd 'A-Za-z0-9 ,.:=_()%+<>-' | cut -c1-200)
  rows+=("$1|$2|$detail")
}

# The state of kitty window $1 in an `ls` reply on stdin: focused, active, none or missing.
# With $2 = pid, its pid instead.
win_info() {
  "$PY" -I -c '
import json, sys
wid, what, out = int(sys.argv[1]), sys.argv[2], "missing"
for o in json.load(sys.stdin):
    for t in o["tabs"]:
        for w in t["windows"]:
            if w["id"] == wid:
                if what == "pid":
                    out = str(w.get("pid", "missing"))
                else:
                    out = "focused" if w.get("is_focused") else ("active" if w.get("is_active") else "none")
print(out)' "$1" "${2:-state}"
}

# Polls the text of window $1 until it matches the extended regex $2, for $3 seconds.
# Leaves the last text in $tmp/text.
wait_text() {
  local end=$((SECONDS + $3))
  while :; do
    kct get-text --match "id:$1" --ansi >"$tmp/text" 2>/dev/null || true
    if grep -Eq -- "$2" "$tmp/text"; then return 0; fi
    [ "$SECONDS" -lt "$end" ] || return 1
    sleep 0.3
  done
}

# Waits up to $2 seconds for file $1 to exist.
wait_file() {
  local end=$((SECONDS + $2))
  until [ -e "$1" ]; do
    [ "$SECONDS" -lt "$end" ] || return 1
    sleep 0.3
  done
}

# Opens a window running python code $1 and prints its kitty id.
py_window() {
  kct launch --type=window --keep-focus --cwd "$tmp/work" "$PY" -I -c "$1"
}

sleeper='import time; time.sleep(300)'

# 1 instance: start it and see it answer.
env -u KITTY_LISTEN_ON -u KITTY_PID -u KITTY_WINDOW_ID -u KITTY_PUBLIC_KEY -u CCWORLD_KITTY_SOCKET \
  KITTY_CONFIG_DIRECTORY="$tmp/config" KITTY_CACHE_DIRECTORY="$tmp/cache" XDG_CACHE_HOME="$tmp/cache" \
  "$KITTY" --config NONE --listen-on "unix:$SOCK" -o allow_remote_control=socket-only \
  --directory "$tmp/work" >/dev/null 2>&1 &
started=$!
if [ "$started" = "${KITTY_PID:-}" ]; then
  echo "live-kitty: the started pid equals this terminal's kitty; refusing to continue" >&2
  started=
  exit 1
fi
up=no
end=$((SECONDS + WAIT_S))
while :; do
  if with_timeout "$WAIT_S" kc ls >"$tmp/ls.json" 2>/dev/null; then up=yes; break; fi
  [ "$SECONDS" -lt "$end" ] || break
  sleep 0.5
done
A=
B=
if [ "$up" = yes ]; then
  add instance PASS "answered ls within ${WAIT_S}s, separate pid"
  A=$(py_window "$sleeper" 2>/dev/null || true)
  B=$(py_window "$sleeper" 2>/dev/null || true)
  B_ms=$("$PY" -I -c 'import time; print(int(time.time() * 1000))')
  case $A$B in *[!0-9]* | "") A=; B= ;; esac
else
  add instance FAIL "no answer to ls within ${WAIT_S}s"
fi

no_windows="no second instance or windows"

# 2 ls-fields
if [ -n "$A" ] && kct ls >"$tmp/ls.json" 2>/dev/null; then
  if res=$("$PY" -I -c '
import json, sys
want = {}
for line in open(sys.argv[1]):
    line = line.split("#")[0].split()
    if len(line) == 2:
        want.setdefault(line[0], set()).add(line[1])
items = {"os_window": [], "tab": [], "window": [], "foreground_process": []}
for o in json.load(sys.stdin):
    items["os_window"].append(o)
    for t in o["tabs"]:
        items["tab"].append(t)
        for w in t["windows"]:
            items["window"].append(w)
            items["foreground_process"].extend(w.get("foreground_processes", []))
missing, extra, n = [], set(), 0
for level, fields in want.items():
    n += len(fields)
    seen = items[level]
    for f in sorted(fields):
        if not seen or not all(f in i for i in seen):
            missing.append(level + "." + f)
    for i in seen:
        extra |= {level + "." + k for k in i if k not in fields}
print("%d expected, missing %s, extra %s" % (n, ",".join(missing) or "none", ",".join(sorted(extra)) or "none"))
sys.exit(1 if missing else 0)' "$helpers/expected-ls-fields.txt" <"$tmp/ls.json"); then
    add ls-fields PASS "$res"
  else
    add ls-fields FAIL "${res:-ls reply not readable}"
  fi
else
  add ls-fields FAIL "$no_windows"
fi

# 3 focus
if [ -n "$B" ]; then
  r=
  for id in "$B" "$A"; do
    kct focus-window --match "id:$id" >/dev/null 2>&1 || true
    sleep 0.5
    s=$(kct ls 2>/dev/null | win_info "$id" 2>/dev/null || echo missing)
    r="$r $s"
  done
  case $r in
    " focused focused") add focus PASS "second then first window focused" ;;
    *active*) add focus SKIP "os window not frontmost, active only:$r" ;;
    *) add focus FAIL "states:$r" ;;
  esac
else
  add focus FAIL "$no_windows"
fi

# 4 osc99-click
if [ -n "$A" ]; then
  rm -f "$tmp/notice" "$tmp/notice.sent"
  kct focus-window --match "id:$A" >/dev/null 2>&1 || true
  if kct launch --type=window --keep-focus --cwd "$tmp/work" "$PY" -I "$helpers/notice.py" "$tmp/notice" "$CLICK_S" >/dev/null 2>&1 \
    && wait_file "$tmp/notice.sent" 5; then
    echo "live-kitty: click the notification now (${CLICK_S}s)" >&2
    if wait_file "$tmp/notice" $((CLICK_S + 5)); then
      case $(cat "$tmp/notice") in
        "click same_id=yes") add osc99-click PASS "click report with the same id" ;;
        "click same_id=no") add osc99-click FAIL "click report with another id" ;;
        *) add osc99-click SKIP "no click within ${CLICK_S}s" ;;
      esac
    else
      add osc99-click SKIP "no click within ${CLICK_S}s"
    fi
  else
    add osc99-click FAIL "notice helper did not start"
  fi
else
  add osc99-click FAIL "$no_windows"
fi

# 5 osc66-probe
if [ -n "$A" ]; then
  rm -f "$tmp/probe"
  if kct launch --type=window --keep-focus --cwd "$tmp/work" "$PY" -I "$helpers/probe.py" "$tmp/probe" >/dev/null 2>&1 \
    && wait_file "$tmp/probe" 8; then
    res=$(cat "$tmp/probe")
    case $res in
      *supported=yes) add osc66-probe PASS "$res" ;;
      *) add osc66-probe FAIL "$res" ;;
    esac
  else
    add osc66-probe FAIL "no reports within 8s"
  fi
else
  add osc66-probe FAIL "$no_windows"
fi

# 6 octants
if [ -n "$A" ]; then
  code='
import sys, time
sys.stdout.write("".join(chr(c) for c in range(0x1CD00, 0x1CD08)) + chr(0x2580) + "\n")
sys.stdout.flush()
time.sleep(300)'
  W=$(py_window "$code" 2>/dev/null || true)
  want=$("$PY" -I -c 'print("".join(chr(c) for c in range(0x1CD00, 0x1CD08)) + chr(0x2580))')
  if [ -n "$W" ] && wait_text "$W" "$want" 6; then
    add octants PASS "9 of 9 glyphs read back"
  elif [ -n "$W" ]; then
    n=$("$PY" -I -c 'import sys; w = sys.argv[1]; t = open(sys.argv[2], errors="replace").read(); print(sum(c in t for c in w))' "$want" "$tmp/text")
    add octants FAIL "$n of 9 glyphs read back"
  else
    add octants FAIL "window did not open"
  fi
else
  add octants FAIL "$no_windows"
fi

# 7 big-erase (B6)
if [ -n "$A" ]; then
  code='
import sys, time
out = sys.stdout
out.write("\x1b[2J\x1b[H\x1b]66;s=2;A\x07")
out.flush()
time.sleep(2)
out.write("\x1b[2;2Hx")
out.flush()
time.sleep(300)'
  W=$(py_window "$code" 2>/dev/null || true)
  seen=no
  end=$((SECONDS + 8))
  done_=no
  while [ -n "$W" ]; do
    kct get-text --match "id:$W" >"$tmp/text" 2>/dev/null || true
    if grep -q A "$tmp/text"; then seen=yes; fi
    if grep -q x "$tmp/text"; then done_=yes; break; fi
    [ "$SECONDS" -lt "$end" ] || break
    sleep 0.3
  done
  if [ "$done_" = no ] || [ "$seen" = no ]; then
    add big-erase FAIL "scale 2 char seen $seen, lower-right write seen $done_"
  elif grep -q A "$tmp/text"; then
    add big-erase FAIL "partial: the scale 2 char survived a write into its block"
  else
    add big-erase PASS "erased whole block"
  fi
else
  add big-erase FAIL "$no_windows"
fi

# 8 ps-env
if [ -n "$A" ]; then
  pid=$(kct ls 2>/dev/null | win_info "$A" pid || true)
  case $pid in
    "" | *[!0-9]*) add ps-env FAIL "window pid not found" ;;
    *)
      if [ -r "/proc/$pid/environ" ]; then
        env_text=$(tr '\0' '\n' <"/proc/$pid/environ" 2>/dev/null || true)
        how=proc
      else
        env_text=$(ps -E -ww -o command= -p "$pid" 2>/dev/null | tr ' ' '\n' || true)
        how=ps-E
      fi
      if grep -Eq "^KITTY_WINDOW_ID=$A\$" <<<"$env_text"; then
        add ps-env PASS "KITTY_WINDOW_ID visible via $how"
      else
        add ps-env FAIL "KITTY_WINDOW_ID not visible via $how"
      fi
      ;;
  esac
else
  add ps-env FAIL "$no_windows"
fi

# 9 ccworld-60s
if [ -z "$CCW" ]; then
  add ccworld-60s SKIP "no ccworld binary built"
elif [ -z "$B" ]; then
  add ccworld-60s FAIL "$no_windows"
else
  bpid=$(kct ls 2>/dev/null | win_info "$B" pid || true)
  printf '{"pid":%s,"sessionId":"live-kitty-1","cwd":"%s","name":"livekitty","status":"idle","startedAt":%s}\n' \
    "$bpid" "$tmp/work" "$B_ms" >"$tmp/fakehome/.claude/sessions/$bpid.json"
  C=$(kct launch --type=window --keep-focus --cwd "$tmp/work" \
    --env "HOME=$tmp/fakehome" --env "CLAUDE_CONFIG_DIR=$tmp/fakehome/.claude" \
    --env "CCWORLD_KITTY_SOCKET=$SOCK" "$CCW" 2>/dev/null || true)
  cpid=$(kct ls 2>/dev/null | win_info "${C:-0}" pid || true)
  case $C$cpid in
    "" | *[!0-9]*) add ccworld-60s FAIL "ccworld window did not open" ;;
    *)
      : >"$tmp/s-kitty"
      : >"$tmp/s-ccw"
      name=no
      alive=yes
      t=0
      while [ "$t" -lt "$SECS" ]; do
        ps -o %cpu=,rss= -p "$started" >>"$tmp/s-kitty" 2>/dev/null || true
        ps -o %cpu=,rss= -p "$cpid" >>"$tmp/s-ccw" 2>/dev/null || alive=no
        if [ "$name" = no ] && wait_text "$C" livekitty 0; then name=yes; fi
        sleep "$STEP"
        t=$((t + STEP))
      done
      if [ "$name" = no ] && wait_text "$C" livekitty 2; then name=yes; fi
      sample_stats() {
        awk 'NR == 1 { first = $2 } { s += $1; n++; last = $2 }
          END { if (n) printf "cpu %.1f rss first %d last %d", s / n, first, last; else printf "no samples" }' "$1"
      }
      detail="kitty $(sample_stats "$tmp/s-kitty"), ccworld $(sample_stats "$tmp/s-ccw"), name shown $name"
      if [ "$alive" = yes ] && [ "$name" = yes ]; then
        add ccworld-60s PASS "$detail"
      else
        add ccworld-60s FAIL "alive $alive, $detail"
      fi
      kct close-window --match "id:$C" >/dev/null 2>&1 || true
      ;;
  esac
fi

# 10 static: scripts are clean
static=
bad=
if command -v shellcheck >/dev/null 2>&1; then
  shellcheck "$here/live-kitty.sh" >"$tmp/sc.out" 2>&1 && static="shellcheck clean" || bad="shellcheck findings"
else
  static="shellcheck not installed"
fi
for f in probe.py notice.py; do
  "$PY" -I -c 'import sys; compile(open(sys.argv[1]).read(), sys.argv[1], "exec")' "$helpers/$f" >/dev/null 2>&1 || bad="$bad $f does not compile"
done
if [ -n "$bad" ]; then add static FAIL "$bad"; else add static PASS "$static, helpers compile"; fi

fails=0
printf '%-12s | %-4s | %s\n' check result detail
for r in "${rows[@]}"; do
  IFS='|' read -r n s d <<<"$r"
  printf '%-12s | %-4s | %s\n' "$n" "$s" "$d"
  [ "$s" != FAIL ] || fails=$((fails + 1))
done
[ "$fails" -eq 0 ]
