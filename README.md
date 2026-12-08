# ccworld

Your Claude Code sessions as a harbour, in a kitty terminal window. One ship per session, and the one that needs you is lit.

![A harbour at night under an aurora with sea ice closing in: ships working, blocked, done, on fire and frozen in, and the lighthouse beam resting on a blocked ship at the pier.](docs/media/hero.gif)

Running five sessions means five terminal tabs and no way to see which one stopped to ask you something. ccworld puts them in one window. Each session is a ship, and its sails, flag and place say what it is doing. A beam from the lighthouse finds the ship that is waiting for you. The lamp itself turns red only when your plan's limit is hit. Press Enter on a ship to jump to that session's terminal window.

The picture is drawn in text cells, so it runs in a terminal and needs no GUI. Its one third-party dependency is `signal-hook`, which brings `signal-hook-registry`, `libc` and `errno` (`Cargo.lock` also lists `errno`'s Windows bindings, which a macOS or Linux build does not use). The rest is the three crates in this repository (`ccworld`, `ccworld-term` and `ccworld-json`), and there is no runtime other than the binary.

## What you see

| | |
|---|---|
| ![Four working ships side by side, with more fish and gulls around the ships that burn more tokens per second.](docs/media/working.gif) | ![A lighthouse beam gliding across the water to a ship that is waiting for permission.](docs/media/blocked.gif) |
| **Working.** Sails set and foam at the stern. Fish and gulls gather around a ship in proportion to the tokens per second it produces, and a dory goes out for each subagent. | **Blocked and asking.** A session that needs a permission, an answer or a plan approval sails to the pier. The beam lights it until you answer. |
| ![One ship going through its states: out at sea under full sail, then done with a lantern at the masthead, then anchored, then flying a red flag, then frosted by the plan limit.](docs/media/done.gif) | ![A ship fires a red flare, then burns where it lies with flames and a glow on the water.](docs/media/error.gif) |
| **Done and anchored.** A finished turn furls the sails and hangs a lantern at the masthead. An anchored ship has furled sails and no lantern. | **Error.** A failed turn fires a red flare, and the ship burns until the session works again. |
| ![The harbour at night as the lighthouse lamp turns red and two red beams sweep round the island and the sea.](docs/media/plan-limit.gif) | ![A selection frame jumping from ship to ship, with the panel at the bottom naming the selected session.](docs/media/selection.gif) |
| **Plan limit.** When your plan's limit is hit, the lamp turns red and two beams sweep round. Sea ice closes in as you use up the limit and thaws when it resets. | **Selection and focus.** Move between ships with the keys. The panel names the session, its branch and its model. Enter switches to its window. |

## Install

ccworld builds from source with the Rust toolchain that `rust-toolchain.toml` pins (rustup installs it on the first build).

```
git clone https://github.com/AidenKre/ccworld
cd ccworld
cargo install --path crates/ccworld --locked
```

This puts `ccworld` in `~/.cargo/bin`. Install it somewhere permanent: the hooks that `ccworld setup` adds point at the path of the binary.

## Set up

1. Add two lines to `kitty.conf`, so ccworld can find kitty's remote-control socket and switch windows:

   ```
   allow_remote_control socket-only
   listen_on unix:kitty
   ```

   They take effect the next time you start kitty. ccworld never edits `kitty.conf` and never restarts kitty. It does talk to the running kitty over that socket: it asks for the window list to see which window has focus, and sends a focus command when you press Enter.

2. Run `ccworld setup`. It lists what it will change in Claude Code's `settings.json` and asks before it writes anything. `--yes` skips the question.
   - It adds a hook for 14 events (session start and end, prompts, permission requests, stops, subagents, compaction and tool use). Each runs `ccworld hook` as an async command with a 10 second timeout.
   - If you have a status line, it offers to wrap it so ccworld can read your plan usage. Your own status line still runs first. With `--yes` it wraps one only if it exists.

3. Restart any Claude Code session that was already running. A session started before setup has no hooks. ccworld shows `no hooks in this session` for it and falls back to the files Claude writes.

To undo it, run `ccworld setup --remove`. It puts the settings file back byte for byte. If you edited the file after setup, it takes out only ccworld's entries and says that it reformatted the file. Run it before you uninstall ccworld.

## Use

Run `ccworld` in a kitty window that is large enough (see Requirements).

| Key | Action |
|---|---|
| `h` `j` `k` `l` or the arrow keys | Move the selection to the nearest ship in that direction |
| `Tab`, `Shift-Tab` | Next or previous session that needs you (blocked, then error, then done) |
| `Enter` | Switch to the selected session's kitty window; on the lighthouse, open the keeper |
| `L` | Select the lighthouse; again to go back to the ship |
| `o` | Open the keeper in a kitty tab, or focus the tab it is in |
| `r` | Rename the selected session |
| `s` | Open the settings screen |
| `q` or `Ctrl-C` | Quit |

The settings screen has three rows: which limit the sea ice follows (auto, 5-hour or 7-day), whether notifications are sent, and the keeper's safety. Use `j` `k` to pick a row, `h` `l` to change it and `Esc` to close. Changes are saved to `~/.config/ccworld/settings.json`.

The screen also shows the keeper's launch profile, which you change in that file: `"keeper": {"dir": "/absolute/path", "model": "sonnet", "name": "keeper", "args": [], "safety": true}`. Every field is optional. While `safety` is on, `args` may hold only `--effort`, `--append-system-prompt`, `--system-prompt`, `--fallback-model`, `--verbose` and `--debug`.

Other commands: `ccworld help` prints the list, `ccworld --version` the version, `ccworld status --json` prints the live sessions and their state for another program to read, and `ccworld bench` measures how long a frame takes to draw.

## Good to know

**`usage unknown`.** The top bar shows plan usage only from a wrapped status line. Claude Code hands the status line its usage numbers; the wrapper saves them and ccworld reads the newest snapshot. The bar says `usage unknown` when no snapshot has a window that has not yet reset, which is the case before a wrapped status line has run in any session, when you have no status line, or when its input carries no `rate_limits`.

**Notifications on macOS.** When a session needs you, fails or hits the plan limit, ccworld asks kitty for a desktop notification, unless that session's own window has focus. macOS shows it only if kitty is allowed under System Settings > Notifications, and a Focus mode can hide it. ccworld cannot tell whether macOS showed it, so a missing permission fails silently. The settings screen turns notifications off.

**Where state lives.** ccworld writes to `~/.local/state/ccworld` (`$CCWORLD_STATE_DIR`, else `$XDG_STATE_HOME/ccworld`): `events/` (the hook lines), `statusline/` (usage snapshots), `names.json` (your renames) and `setup/` (the copies `ccworld setup --remove` restores from). Its settings are in `~/.config/ccworld/settings.json` (`$CCWORLD_CONFIG_DIR`, else `$XDG_CONFIG_HOME/ccworld`). Run `ccworld setup --remove` before you delete the state directory. ccworld refuses a state directory that other users can read or write (`chmod 700` it).

**Environment variables.** ccworld reads these and nothing else from its environment:

| Variable | Used for |
|---|---|
| `HOME` | Required, as an absolute path. Everything below defaults to a place under it. |
| `CLAUDE_CONFIG_DIR` | Claude Code's directory, `~/.claude` by default |
| `CCWORLD_STATE_DIR`, `XDG_STATE_HOME` | The state directory above |
| `CCWORLD_CONFIG_DIR`, `XDG_CONFIG_HOME` | The settings directory above |
| `CCWORLD_KITTY_SOCKET`, `KITTY_LISTEN_ON`, `KITTY_PID` | Finding kitty's socket, in that order |
| `TMPDIR` | `/tmp` if unset. Where kitty's `kitty-<pid>` socket is looked for (with `KITTY_PID`, else by scanning) whenever neither `CCWORLD_KITTY_SOCKET` nor `KITTY_LISTEN_ON` is set; where `ccworld bench` writes; what `ccworld setup` treats as a place no installed binary should live; and the first place a probe file is made to learn your user id where `/proc` does not exist (macOS). If it cannot be written, ccworld tries `/tmp` and `/var/tmp` next, so the hooks still work |
| `PATH` | Finding the programs ccworld starts by name: `ps`, `stty` (then `/bin/stty`), `date`, and `sh`, which runs your own status line |

A relative path in any of the directory variables is ignored.

**A terminal left broken.** A normal quit, `Ctrl-C`, SIGTERM, SIGHUP, SIGQUIT and a panic put the terminal back. SIGKILL, a lost ssh connection or a power cut cannot, and leave the alternate screen on, the cursor hidden and the terminal in raw mode. Fix it with:

```
printf '\033[?1049l\033[?25h\033[?1004l\033[?2004l\033[?2048l'; stty sane
```

or run `reset`.

## Requirements

- kitty, on macOS or Linux. ccworld finds kitty through its remote-control socket, so a session inside tmux or screen cannot be switched to.
- Claude Code, with the hooks from `ccworld setup`.
- A window of at least 136 x 40 cells. Below that ccworld shows a message instead of the harbour.
- Two picture modes, chosen at start. The fine mode needs 272 x 80 cells and a kitty that supports text sizing (OSC 66; ccworld probes for it at start and checks no version). It draws labels at twice the size. Otherwise ccworld runs in the coarse mode at 136 x 40 cells, with the same picture and plain labels.

## How it works

Claude Code runs `ccworld hook` on each event, and the hook appends one small line to a private per-session file. ccworld tails those files, reads Claude's own session and transcript files as a fallback, and turns them into a state per session: working, blocked, done, anchored, limited or error. That state decides where each ship sails and how it looks. Each frame is drawn as pixels, packed into text cells, and diffed against the last one so that only the cells that changed are written to the terminal. It repaints five times a second and uses about 1% of one core.

## License

MIT. See `LICENSE`.
