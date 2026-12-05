# ccworld

Your Claude Code sessions as a harbour, in a kitty terminal window. One ship per session, and the one that needs you is lit.

![A harbour at night under an aurora with sea ice closing in: ships working, blocked, done, on fire and frozen in, and the lighthouse beam resting on a blocked ship at the pier.](docs/media/hero.gif)

Running five sessions means five terminal tabs and no way to see which one stopped to ask you something. ccworld puts them in one window. Each session is a ship, and its sails, flag and place say what it is doing. The lighthouse lamp turns red and its beam finds the ship that is waiting for you. Press Enter on a ship to jump to that session's terminal window.

The picture is drawn in text cells, so it runs in a terminal and needs no GUI. It has one dependency, `signal-hook`, and no runtime other than the binary.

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

   They take effect the next time you start kitty. ccworld never touches a running kitty.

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
| `Enter` | Switch to the selected session's kitty window |
| `r` | Rename the selected session |
| `s` | Open the settings screen |
| `q` or `Ctrl-C` | Quit |

The settings screen has two rows: which limit the sea ice follows (auto, 5-hour or 7-day), and whether notifications are sent. Use `j` `k` to pick a row, `h` `l` to change it and `Esc` to close. Changes are saved to `~/.config/ccworld/settings.json`.

Other commands: `ccworld help` prints the list, `ccworld --version` the version, and `ccworld bench` measures how long a frame takes to draw.

## Requirements

- kitty, on macOS or Linux. ccworld finds kitty through its remote-control socket, so a session inside tmux or screen cannot be switched to.
- Claude Code, with the hooks from `ccworld setup`.
- A window of at least 136 x 40 cells. Below that ccworld shows a message instead of the harbour.
- Two picture modes, chosen at start. The fine mode needs 272 x 80 cells and a kitty that supports text sizing (OSC 66; ccworld probes for it at start and checks no version). It draws labels at twice the size. Otherwise ccworld runs in the coarse mode at 136 x 40 cells, with the same picture and plain labels.

## How it works

Claude Code runs `ccworld hook` on each event, and the hook appends one small line to a private per-session file. ccworld tails those files, reads Claude's own session and transcript files as a fallback, and turns them into a state per session: working, blocked, done, anchored, limited or error. That state decides where each ship sails and how it looks. Each frame is drawn as pixels, packed into text cells, and diffed against the last one so that only the cells that changed are written to the terminal. It repaints five times a second and uses about 1% of one core.

## License

MIT. See `LICENSE`.
