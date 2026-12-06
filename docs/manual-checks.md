# Manual checks

Facts the first build rests on that need a live Claude Code session. Every code path below
already has a fallback and tests against fakes; these checks show which way reality goes.

Rules for every check:

- Use an isolated Claude config: `export CLAUDE_CONFIG_DIR=$(mktemp -d)`, then
  `ccworld setup --yes`. Never use your real sessions. Setup in that directory needs no kitty
  change, and no check here touches your running kitty.
- Record field names and yes/no only. Never paste transcript text, paths, session ids or tokens:
  the repository is public.
- The result goes as one row in `.notes/build/facts-claude.md` (or `facts-kitty.md`), kept by
  the owner.
- Placeholders: `<sid>` is a session id, `<pid>` a process id, `<state>` the ccworld state
  directory (`$CCWORLD_STATE_DIR`, else `$XDG_STATE_HOME/ccworld`).

## Kitty

1. Run `scripts/live-kitty.sh` and copy its table into `facts-kitty.md`. It opens its own
   second kitty instance on a private socket and covers every kitty fact. Nothing else on this
   page repeats them.

## Claude Code

2. PermissionRequest for AskUserQuestion and ExitPlanMode.
   Steps: start `claude`; ask it to ask you a question with AskUserQuestion; then enter plan
   mode and let it call ExitPlanMode. Look at `<state>/events/` for a `PermissionRequest` line
   with that `tool_name`.
   Look for: yes or no per tool. Depends on: `model::machine::hooks` (`permission_request`).
   Fallback: `PreToolUse` for the same tools and the transcript fallback in
   `model::machine::fallback`; the ship shows blocked later, not never.
   Answered (Claude Code 2.1.337): yes for both tools. `PermissionRequest` carries `tool_name`
   `AskUserQuestion` and `ExitPlanMode`, and each also fires `PreToolUse`, before the request.

3. How Esc and a denial show in the transcript.
   Steps: trigger a permission prompt and answer No; trigger another and press Esc. Read the
   newest transcript lines with `tail -n 5 <transcript> | jq 'del(.message)'` (drop the text).
   Look for: the values of `toolDenialKind` and `permissionDecision` on the user line, and
   whether Esc writes an interrupt line (note only its field names, not its text).
   Depends on: `claude::transcript` (`toolDenialKind`, interrupt detection). Fallback: the
   next hook event or a changed `sessions/<pid>.json` status clears the blocked state.
   Answered (2.1.337): a denial writes `toolDenialKind` = `user-rejected` and a
   `permissionDecision` object with `decision` and `source` (an approval writes `decision` =
   `accept`); Esc writes an interrupt line.

4. StopFailure under auto-continue.
   Steps: set `autoContinueAtUsageLimit` in the isolated settings, run a session into a limit
   or a forced API error. Look for: a `StopFailure` line in `<state>/events/` (yes or no), and
   whether `Stop` also fires. Depends on: `model::machine::hooks` (`StopFailure`, `rate_limit`).
   Fallback: the transcript's error line (`isApiErrorMessage`) in `claude::transcript`.

5. Retried transient API errors.
   Steps: cause a transient failure that Claude Code retries and then succeeds (for example
   briefly disconnect the network). Look for: whether `isApiErrorMessage: true` lines are
   written for the retried attempts. If yes, a false error notice can show.
   Depends on: `claude::transcript` (`isApiErrorMessage`). Fallback: an error line followed by
   later assistant lines is ignored; record whether that is enough.

6. `sessions/<pid>.json` status on approval.
   Steps: while a prompt is open, run `jq .status "$CLAUDE_CONFIG_DIR/sessions/<pid>.json"`
   every second; approve. Look for: the status before, during and after approval, and what
   `shell` and `waiting` mean (which action produces each). If it changes on approval, the
   "approved but still Blocked" limit can end. Depends on: `claude::sessions` (status mapping,
   `waiting` maps to `Other`). Fallback: the next `PreToolUse`/`PostToolUse` clears blocked.
   Answered (2.1.337): the status goes `idle`, `busy`, `waiting` (prompt open), `busy`, `idle`
   around an approval, so it does change on approval. `shell` was not observed. Fields of the
   file: `asksForConvertedSkills`, `cwd`, `entrypoint`, `kind`, `messagingSocketPath`, `name`,
   `nameSince`, `nameSource`, `peerFeatures`, `peerProtocol`, `pid`, `pidDomain`, `procStart`,
   `sessionId`, `startedAt`, `status`, `statusUpdatedAt`, `updatedAt`, `version`.

7. The shell behind `statusLine.command`.
   Steps: after setup, put `echo "$0 $SHELL"` wrapped as a second status-line command
   (`ccworld statusline -- 'echo "$0"'`) and read what is printed. Look for: `sh`, `bash` or
   the login shell. Depends on: `claude::settings` (`shell_quote`, command string).
   Fallback: the command is quoted for POSIX `sh`; report if it is not that.

8. A slow status line.
   Steps: wire `ccworld statusline -- 'sleep 8; echo x'`. Watch the status line for a minute.
   Look for: whether Claude Code kills or abandons a run over 5 s, and how often it refreshes.
   Depends on: `statusline` (`ORIGINAL_DEADLINE`, 5 s on the wrapped command). Fallback: the
   wrapper gives up at 5 s and prints ccworld's own part only.

9. `PreToolUse` carries `tool_use_id`.
   Steps: run any tool; read the `PreToolUse` line in `<state>/events/` and check for the key.
   Depends on: `claude::hook_input` (`tool_use_id`), `model::machine` (pairing a tool's start
   and end). Fallback: pair by tool name and order.
   Answered (2.1.337): yes, `PreToolUse` carries `tool_use_id` (stored as `tuid`);
   `PermissionRequest` does not.

10. Linux `CLK_TCK` = 100 (only if a Linux box is at hand).
    Steps: `getconf CLK_TCK`. Depends on: `procs` (`CLK_TCK` constant). Fallback: none; a
    different value skews CPU and process start times by that factor.

## Terminal

11. Quit with `q` in kitty.
    Steps: in a kitty window of your own, run `cargo run --release`, then press `q`.
    Look for: a working terminal afterwards: your shell prompt, typed characters echoed,
    no leftover picture, cursor visible. Depends on: `crates/term` (`tty`, `kitty` cleanup).

12. SIGTERM.
    Steps: run `cargo run --release` in a kitty window you can spare; from another window
    `kill -TERM <pid>` (ccworld's pid from `pgrep -n ccworld`). Look for: the same clean
    terminal as check 11. Depends on: `crates/term` signal handling.

13. Closing the window.
    Steps: run `ccworld` in a spare kitty window, then close that window with its close
    button. Look for: no ccworld process left in `pgrep ccworld` after a few seconds, and
    your other windows untouched. Depends on: `crates/term` (SIGHUP and a closed tty).

## Look and feel

14. The reduced snowfall. Watch ccworld for a few minutes while it snows. Look for: whether
    the snowfall looks right at your window size; the owner may tune `FLAKES_PER_K2`.

## Measure

Memory over a night: start ccworld, then every hour (a loop is fine) record
`ps -o rss= -p <pid>` (kilobytes) and expect a flat line. A steady climb is a leak: report
the first and last values and the hours between them.
