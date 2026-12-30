# ccworld

Your Claude Code sessions as a harbour, in a terminal window. One ship per session, and the one that needs you is lit. It is made for kitty; [other terminals](#other-terminals) get less.

![A harbour at night under an aurora with sea ice closing in: ships working, blocked, done, on fire and frozen in, and the lighthouse beam resting on a blocked ship at the pier.](docs/media/hero.gif)

Running five sessions means five terminal tabs and no way to see which one stopped to ask you something. ccworld puts them in one window. Each session is a ship, and its sails, flag and place say what it is doing. A beam from the lighthouse finds the ship that is waiting for you. The lamp itself turns red only when your plan's limit is hit. Press Enter on a ship to jump to that session's terminal window.

The picture is drawn in text cells, so it runs in a terminal and needs no GUI. Its one third-party dependency is `signal-hook`, which brings `signal-hook-registry`, `libc` and `errno` (`Cargo.lock` also lists `errno`'s Windows bindings, which a macOS or Linux build does not use). The rest is the three crates in this repository (`ccworld`, `ccworld-term` and `ccworld-json`), and there is no runtime other than the binary.

## What you see

| | |
|---|---|
| ![Four working ships side by side, with more fish and gulls around the ships that burn more tokens per minute.](docs/media/working.gif) | ![A lighthouse beam gliding across the water to a ship that is waiting for permission.](docs/media/blocked.gif) |
| **Working.** Sails set and foam at the stern. Fish and gulls gather around a ship in proportion to the tokens per minute it and its subagents produce, and a dory goes out for each subagent. The keeper's subagents fly round the lighthouse as owls with lanterns, at most six. | **Blocked and asking.** A session that needs a permission, an answer or a plan approval sails to the pier. The beam lights it until you answer. In kitty and Ghostty a man with a lantern walks out from the lighthouse to stand beside it, lights a fire once it has waited ten minutes, and walks home when you answer; at most four are out. |
| ![One ship going through its states: out at sea under full sail, then done with a lantern at the masthead, then anchored, then flying a red flag, then frosted by the plan limit.](docs/media/done.gif) | ![A ship fires a red flare, then burns where it lies with flames and a glow on the water.](docs/media/error.gif) |
| **Done and anchored.** A finished turn furls the sails and hangs a lantern at the masthead. An anchored ship has furled sails and no lantern. | **Error.** A failed turn fires a red flare, and the ship burns until the session works again. |
| ![The harbour at night as the lighthouse lamp turns red and two red beams sweep round the island and the sea.](docs/media/plan-limit.gif) | ![Four thin orange brackets blinking round the selected ship and jumping from ship to ship, with the panel at the bottom naming the selected session.](docs/media/selection.gif) |
| **Plan limit.** When your plan's limit is hit, the lamp turns red and two beams sweep round. Sea ice starts to form once you have used 75% of the limit (you can choose where), closes in fully at the limit and thaws when it resets. Ten minutes after the limit is hit a frost fair opens on the ice: one tent for each half hour left, at most eight, and the last comes down a minute before the reset. Where the terminal shows pictures, skaters come out for two minutes in every ten. | **Selection and focus.** Move between ships with the keys; thin orange brackets blink round the selected one, stepping in a pixel every second. The panel names the session, its branch and its model. Enter switches to its window. |

The top bar shows each plan window with its share used and when it resets (`5h 61% · resets 13:05 (1h 00m 02s)`). The bracket is the time left: days and hours from 48 hours (`3d 4h`), then every unit from the largest that is not zero, with seconds (`1d 23h 59m 59s`, `4h 03m 12s`, `59s`); it is gone once the window has reset. When the bar is tight the seven-day countdown goes first, then the five-hour one, before any other text is cut ([record 0127](docs/decisions/0127-the-top-bar-counts-down-to-each-reset-on-the-existing-tick.md)).

Beside each ship is a label with the session's name and one figure for what it is doing: tokens per minute while it works (the output of the last 60 seconds, as `840/min`, `1.4k/min` or `14k/min`), what it waits for and how long, how long ago it finished, `error`, `limit` when a plan limit has stopped it (the panel and the top bar say when it resets), or `cut off` when that limit has lifted and two minutes later the session has neither gone on nor been looked at ([record 0192](docs/decisions/0192-a-session-that-a-plan-limit-stopped-is-marked-cut-off.md)). A working session that has shown no sign of life for 10 minutes (no hook event, transcript line or subagent write) reads `quiet 18m` where the rate stood, and its panel starts with the same words; its ship's sails hang slack and it leaves no wake. The next sign brings the rate, the full sails and the wake back ([record 0236](docs/decisions/0236-a-quiet-ship-s-sails-hang-slack.md)). While a cold prompt cache has words to show, they keep the label and only the panel says `quiet`. While the session has subagents the label ends with how many, in any state: `api 1.4k/min · 3 agents`. Where ships crowd, the count is left off before any ship loses its name or figure.

When two live sessions have edited the same file within 30 minutes of each other, the panel of each says so: `also edited by api: routes.rs, 3m ago`, or `api edited this in another worktree: routes.rs, 3m ago`. Both ships trail a torn scrap of fishing net with cork floats at the stern, with corks of one colour, so you can see which two belong together; sessions linked through a third one share its colour. A pair keeps its colour while others come and go. There are four dyes, and any further net has plain pale corks: the panel then says who the other session is ([record 0237](docs/decisions/0237-sessions-that-edited-one-file-trail-nets-with-the-same-corks.md)). Edits made by shell commands are not seen, so a ship with no net is no promise.

For a session that has just finished, the panel also says how big the turn was: `finished 4m ago · took 38m · 14 files edited`. The time runs from your prompt to the end of the turn, and the files are the different ones its editing tools changed, its subagents' among them; what a shell command changed is not counted. A part ccworld does not know is left out: both without hooks, and the files when it saw no edit. ccworld remembers 64 files a session, so a larger turn reads `64+ files edited` ([record 0201](docs/decisions/0201-a-finished-turns-size-is-told-only-from-what-hooks-said.md)).

**A cold prompt cache.** A message sent after a session's prompt cache has expired reads the whole conversation again at full price. Over the last ten minutes of the cache's life (or its last half, for a five-minute cache) the ship slowly freezes into a faceted block of ice crystal, from the waterline up, and it is fully encased once the cache has expired. The label says `cold in 8m`, then `cold 158k`: the tokens the next message will read again. The panel for the selected ship says what to do: any message keeps the cache warm and `/compact` is cheap before it goes cold; after, `/clear` if you do not need the history. The clock starts at the session's last main-thread request (a subagent's requests do not keep it warm), and the cache's life is the one the session's own transcript reports; when the transcript does not say, nothing is shown. Only conversations of 50k tokens or more freeze. Permission, question, error and plan-limit words keep priority in the label. The countdown is read from the transcript's timestamps, so it can be a few minutes off.

## Install

ccworld builds from source with the Rust toolchain that `rust-toolchain.toml` pins (rustup installs it on the first build).

```
git clone https://github.com/AidenKre/ccworld
cd ccworld
cargo install --path crates/ccworld --locked
```

This puts `ccworld` in `~/.cargo/bin`. Install it somewhere permanent: the hooks that `ccworld setup` adds point at the path of the binary.

A normal install leaves out the tools for working on ccworld itself: [the resource profiler](#the-resource-profiler) (`--profile`, `CCWORLD_PROFILE` and `ccworld profile`) and `ccworld bench`. It refuses those commands and says how to reinstall, and ignores the variable. For them, install the dev build over it:

```
cargo install --path crates/ccworld --locked --features dev
```

`make install` (`make install FEATURES=dev` for the dev build) installs to the same place with profile-guided optimisation, which uses slightly less CPU in a large window: it builds ccworld twice and runs the bench for a minute in between ([record 0170](docs/decisions/0170-the-release-build-is-thin-lto-and-make-install-adds-a-profile.md)).

## Try it first

`ccworld demo` shows a made-up harbour in the same kitty window, with nothing set up and without reading any of your files. Ships work, finish, ask for permission and catch fire, over and over. `q` quits.

## Set up

1. Add two lines to `kitty.conf`, so ccworld can find kitty's remote-control socket and switch windows:

   ```
   allow_remote_control socket-only
   listen_on unix:kitty
   ```

   They take effect the next time you start kitty. ccworld never edits `kitty.conf` and never restarts kitty. It does talk to the running kitty over that socket: it asks for the window list to see which window has focus and, while its own window has no focus, whether its tab is hidden, and sends a focus command when you press Enter. While [the porthole](#the-porthole) is open it also reads the text of that one session's window, and after you press `i` there it sends that window what you type. Opening [the keeper](#the-keeper) focuses its tab, or starts a new one, first closing any leftover keeper window whose process has ended.

2. Run `ccworld setup`. It lists what it will change in Claude Code's `settings.json` and asks before it writes anything. `--yes` skips the question.
   - It adds a hook for 14 events (session start and end, prompts, permission requests, stops, subagents, compaction and tool use). Each runs `ccworld hook` as an async command with a 10 second timeout.
   - With Claude Code 2.1.335 or later it adds a 15th, `Interrupt`, so a session you stop with `Esc` shows as rested at once rather than some seconds later. Claude Code runs this one synchronously (it ignores `async` there), with the same timeout. Setup asks `claude --version`; if that gives no answer or an older version, it leaves the hook out and says so, because an older Claude Code warns about the unknown name at every start. Run setup again after updating Claude Code.
    - Claude Code tells only a status line how much of your plan is used. If you have one, setup offers to wrap it so ccworld can read that; your own status line still runs first. If you have none, it offers to add one that prints nothing (Claude Code keeps an empty row for it). With `--yes` it wraps one only if it exists, adds none and says so.

3. Restart any Claude Code session that was already running. A session started before setup has no hooks. ccworld shows `no hooks in this session` for it and falls back to the files Claude writes.

To undo it, run `ccworld setup --remove`. It puts the settings file back byte for byte. If you edited the file after setup, it takes out only ccworld's entries and says that it reformatted the file. Run it before you uninstall ccworld.

### A key that jumps to ccworld

While ccworld runs, its kitty window carries the user variable `ccworld`. Add one line to `kitty.conf` and that key brings you to ccworld from any tab:

```
map cmd+shift+h remote_control !focus-window --match var:^ccworld$
```

A `remote_control` command mapped in `kitty.conf` needs no `allow_remote_control`, with or without the `!`. The `!` only tells kitty to ignore the error when no window matches, so with ccworld not running the key does nothing. kitty matches a variable by regular expression, so the pattern is anchored: plain `var:ccworld` would also select the keeper's window, whose variable is `ccworld_keeper`. ccworld removes the variable when it exits, on a quit, a signal or a panic. A process that is killed outright or crashes hard cannot, and leaves the variable on its window, so the key then focuses that window until it is closed or the variable is cleared. Why a variable and not the title: [record 0091](docs/decisions/0091-the-ccworld-window-is-marked-by-a-user-variable.md).

## Use

Run `ccworld` in a terminal window that is large enough (see Requirements).

While another tab is in front of ccworld's, it draws nothing; sessions, notifications, token totals and the keeper go on, and the picture is back the moment you are, with every ship in its place. It draws nothing either while the terminal is not reading what it writes ([record 0190](docs/decisions/0190-a-frame-is-handed-over-without-waiting-and-none-is-drawn-for-a-terminal-that-does-not-read.md)). A window you can see is drawn whether or not it has focus, and so is one ccworld cannot tell about ([record 0099](docs/decisions/0099-nothing-is-drawn-while-ccworlds-tab-is-hidden.md)). To measure the saving, with a [dev build](#install), run `ccworld --profile` for a few minutes with another tab in front for part of the time: `ccworld profile report --last 1` says how many seconds were hidden and sets the CPU, memory and footprint of the drawn time beside those of the hidden time. Runs written before this was recorded count as drawn throughout.

ccworld's window title, which kitty shows on the tab, says who waits for you while you are elsewhere: `2 need you: api, web` for the sessions that are blocked or failed (the keeper's too, as `keeper`), longest waiting first, and otherwise `ccworld`. A finished turn is not counted, so the number can be lower than the top bar's "need you". Names that do not fit are counted, as `+2`. The title from before ccworld comes back when it quits or panics. A tab you have named yourself keeps your name ([record 0199](docs/decisions/0199-the-window-title-names-who-waits.md)).

| Key | Action |
|---|---|
| `h` `j` `k` `l` or the arrows | Move to the nearest ship drawn that way on the screen, preferring ships that lie more that way than sideways; a ship more than three times as far across as along does not count. With nothing that way the key comes round from the far edge, to the ship nearest in height or column. Each press goes only by where the ships are drawn, whatever was pressed before, so the opposite key does not always bring you back ([record 0095](docs/decisions/0095-the-walk-keys-go-to-the-nearest-ship-drawn-that-way.md)). The lighthouse is not on the walk: only `L` (Shift-l) selects it ([record 0086](docs/decisions/0086-shift-l-selects-the-lighthouse-and-o-is-left-free.md)) |
| `Tab`, `Shift-Tab` | Next or previous session that needs you (blocked, then error, then done, then cut off), and after those the ships behind `+N hidden`. A hidden ship is drawn while it is selected, in place of the least important ship of its zone ([record 0200](docs/decisions/0200-a-selected-hidden-ship-takes-a-drawn-ships-place.md)) |
| `n` | Highlight the next session that needs you, in the order `Tab` uses, without switching to its window: `Enter` does that. From a selection that does not need you, the one that has waited longest; after the last, round to the first |
| `Enter` | Switch to the selected session's kitty window; on the lighthouse, open the keeper in a kitty tab, or focus the tab it is in |
| `L` | Select the lighthouse; again to go back to the ship. A walk key while it is selected goes to the ship that way as seen from the lighthouse |
| `p` | Open [the porthole](#the-porthole) on the selected session, or from the lighthouse on [the keeper](#the-keeper); `p`, `q` or `Esc` closes it |
| `r` | Rename the selected session |
| `s` | Open the settings screen |
| `u` | Open the token usage table; `u` or `Esc` closes it |
| `w` | Open the watch: what happened in the last hours; `w`, `q` or `Esc` closes it |
| `?` | Open the legend: what the signs of the picture mean, and the keys; `?`, `q` or `Esc` closes it |
| `q` or `Ctrl-C` | Quit |

### The porthole

`p` opens a box over the harbour with the selected session's terminal screen in it, colours and all, under the session's name and state, so you can see what it is asking without leaving ccworld. It is read several times a second while it changes, only while the box is open and ccworld's own picture is in sight. A window larger than the box shows its bottom rows, where the prompt and the permission dialogs are, is cut on the right, and the box says so. Nothing read from a window is stored or logged ([record 0195](docs/decisions/0195-the-porthole-reads-one-sessions-screen.md)).

While looking, `↑` or `k` and `↓` or `j` move one line, `PageUp` and `PageDown` a page, and `End` or `G` go back to the live end; the mouse wheel and the trackpad work too, since kitty sends them as the arrows. The view first moves over the rows the box had no room for. Above the screen's top the session itself is asked to scroll, which works when it runs on the alternate screen (Claude Code's `"tui": "fullscreen"`); otherwise the box says there is no more to show. A session scrolled this way moves in its own window too, and is put back to its live end when the box closes, when you start typing and when ccworld goes out of sight or quits ([record 0202](docs/decisions/0202-scrolling-from-the-porthole-is-a-closed-set-of-steps.md)).

`i` in the open box starts typing. The frame turns double and names the session, and from then every key and paste goes to that session's window: `Esc`, `q` and `Ctrl-C` too, so none of them closes or quits ccworld. `Ctrl-]` stops typing; neither Claude Code nor kitty uses it by default. Typing also stops by itself when ccworld goes out of sight, when the window gets too small for the box, when the session ends or moves to another window, and when a key cannot be sent, and the box says why; nothing more is sent until you press `Esc` and `i` again. Keys and pastes are passed on, `Delete`, `Home`, and keys held with `Option`, `Shift` or `Ctrl` such as `Option-Return` and `Shift-Return` included; function keys are not ([record 0232](docs/decisions/0232-while-typing-the-terminal-tells-every-key-apart.md)). While typing, a click in the box reaches the session if it runs on the alternate screen (as Claude Code fullscreen does), the wheel still scrolls, and selecting text in ccworld's own window needs `Shift` ([record 0234](docs/decisions/0234-while-typing-clicks-go-to-the-session.md)). A paste over 32 KiB is not sent ([record 0196](docs/decisions/0196-typing-goes-only-to-the-window-the-porthole-shows.md)).

The porthole needs kitty's remote control, set up as above; without it the box says so.

The settings screen has six rows: which limit the sea ice follows (auto, 5-hour or 7-day), the share of that limit at which the ice starts to form (0% to 95% in steps of 5, 75% by default; below it there is no ice, and from it to 100% the ice grows from none to full), whether notifications are sent, the clock, the snow, and the keeper's safety. The clock row writes every time of day as 24-hour (`13:05`, the default) or 12-hour (`1:05 PM`): the reset times in the top bar, on a ship's label and in the panel, in notifications, in the token usage hours and in the time the keeper's `usage.md` was written. It is the `clock` setting in the settings file, `"24h"` or `"12h"`; the days and dates around the times do not change. The snow row sets how much snow falls: off, light, normal (the default), heavy or extra heavy. It is the `snow` setting in the settings file, `"off"`, `"light"`, `"normal"`, `"heavy"` or `"extra"`, and takes effect on the next tick. Use `j` `k` to pick a row, `h` `l` to change it and `Esc` to close. Changes are saved to `~/.config/ccworld/settings.json`. While that file cannot be read (a half-saved hand edit, say), the settings last read from it stay in force, the top bar says so, the keeper is not opened and nothing is written to the file.

The token usage table (`u`) lists every session with tokens in the range, ended ones too: its name and folder, whether it is live, output, its share of all output, input, cache write, cache read, the share of requests that found the cache cold, and the output of its subagents, with a total row. Counts read as `412k` and `1.2M`. `[` and `]` step the range from 1 hour to 12 months and all time (5 hours at first), `j` `k` move the row, `h` `l` choose the sort column (largest first, output at first) and `Enter` goes to a live session's window; on an ended session it says why it cannot. `d` shows the chosen session's totals period by period over the same range: one row for each hour (newest first) for ranges up to 7 days, one for each local day for longer ones, with the same columns and a total, and nothing for a period with no tokens; `[` `]` change the range there, `j` `k` scroll, `d` or `Esc` go back to the table on the same row and `u` closes it ([record 0057](docs/decisions/0057-a-sessions-periods-are-worked-out-from-the-same-history.md)). The table keeps up with new totals while it is open. It reads the totals ccworld keeps in `tokens/` ([record 0045](docs/decisions/0045-token-totals-live-in-a-history-file-of-ccworlds-own.md)): until the first reading of the transcripts has finished its title says how many files are read and that the rows are incomplete, and a range longer than the history says where the data starts. It never deletes a transcript and does not touch Claude Code's `cleanupPeriodDays`. It is drawn only in a window of at least 136 columns by 40 rows ([record 0046](docs/decisions/0046-the-token-table-is-a-box-over-the-picture-kept-by-id.md)).

The watch (`w`) says what happened in the last hours, from the [logbook](docs/decisions/0188-the-logbook-is-a-file-of-state-changes-with-one-writer.md): a line that sums it up (how many sessions finished, waited for you and for how long, or failed), when ccworld was not open, any plan limit hit, and one row for each session that waited, failed, was limited or finished, with what it does now, how long it waited for you in the span and its latest event. Waiting is a session that was asking for a permission, an answer or a plan approval; time in which ccworld was not open is never counted. Rows are ordered by time waited, then by the latest event. `[` `]` change the span between 1, 4, 12 (at first) and 24 hours up to now, `j` `k` move the row, `Enter` goes to a live session's window (on an ended session it says why it cannot) and `w`, `q` or `Esc` close it. The logbook is read when the box opens or the span changes, and at most every 10 seconds while it stays open. It fits the same windows as the token usage table.

The screen also shows [the keeper's profile](#the-profile).

Other commands: `ccworld help` prints the list, `ccworld --version` the version, `ccworld status --json` prints the live sessions and their state for another program to read, `ccworld usage --json` prints the plan usage saved from the status line (the five-hour and seven-day windows, each with `used_percentage`, a rounded whole number, and `resets_at`, in Unix epoch seconds, and `age_ms`, in milliseconds, or `{}` when none is saved; a state directory other users can read is refused with `{}` and one line on standard error), `ccworld tokens --json` prints the token totals (below, under Token totals) per session over a window, and, in a [dev build](#install), `ccworld bench` measures how long a frame takes to draw, which part of the drawing takes it, and what the frame writes (`--check` adds a matrix of window sizes, fleet sizes and sea states and fails on a broken budget, `--quick` runs a few of that matrix, `--snow` measures every level of the drifting snow, the levels of the `snow` setting, and prints what each adds by itself, `--json` prints every figure for a program to read, `--live SECS` runs the real app for that long and reads its memory footprint and tick times at 272x80, with `--all` also at every other benched window size, each in a process of its own, and `--size COLSxROWS` at one of them alone). [The debug log](#the-debug-log) has its own commands.

## The debug log

`ccworld --debug` (or `ccworld run --debug`, or `CCWORLD_DEBUG=1`) writes a log for finding out why something went wrong. It is off unless you ask, and costs nothing when off. `CCWORLD_DEBUG=trace` also writes the noisy events. The hook, the status line and the keeper's hooks never start it.

The log is kept on your machine only, in `~/.local/state/ccworld/debug/` (under `$CCWORLD_STATE_DIR` or `$XDG_STATE_HOME` if you set them), one JSON object per line with the time in milliseconds, a level, the part of the app and the event. Each file holds at most 8 MiB and the newest five are kept. A thread of its own writes it, so a slow disk never slows the harbour; if lines pile up faster than they can be written, some are dropped and the count is logged.

What is in it: when ccworld started and stopped and why, the version, window size and directories, and panics with their message (cut to 200 characters, as a panic message can quote what the program was handling) and backtrace. What is never in it: what you typed, prompts, replies, tool input or output, or the names you gave sessions. Session ids are cut to 8 characters, paths show `~` for your home directory, and files are named by a short hash. Check a log before you share it all the same.

The events, by area (`--debug` writes info, warn and error; `CCWORLD_DEBUG=trace` adds the rest):

| Area and event | Level | Fields |
|---|---|---|
| `app` `resize` | info | `cols`, `rows` |
| `keys` `key` | trace | `key` (a name such as `Tab`, `Enter`, `Esc`; a command letter as itself; any other character just `char`), `mode` (`fleet`, `rename`, `settings`, `usage` for the token table, `watch`, `porthole`, `typing`, `legend`, `small`). Characters typed into the rename editor are always `char`, and every key typed to a session is `typed`. |
| `keys` `paste` | trace | `mode`, `text` (only `<N chars>`) |
| `app` `rename` | info | `id`, `action` (`set` or `clear`), `name` (only `<N chars>`), `saved` |
| `sessions` `added`, `removed`, `state` | info | `id`, `state` or `from` and `to`, `reason` (a hook event name such as `Stop`, `found`, `restarted`, `session_end`, `process_gone`, `file_gone`, `session file`) |
| `sessions` `poll` | trace | `sessions`, `alive`, `events`, `transcripts` (counts) |
| `app` `frame_overrun` | debug | a frame over 10 ms: `total_us` and the time of each phase (`poll_us`, `notify_us`, `compose_us`, `present_us`; `present_us` ends when the frame is handed to the thread that writes it) |
| `layout` `slot` | debug | `id`, `from`, `to` (`area/number` or `none`) |
| `cold` `band` | debug | `id`, `from` (`warm`, `freezing`, `cold`, or `new`), `to`, `amount` (0 to 256) |
| `keeper` `open` | info | `folder` (the folder's name only), `safe` |
| `keeper` `answer` | info or warn | `outcome` (`opened`, `focused`, `not_opened`, `lost`), `reason` (a kind such as `unsupported`, `failed`; never its words) |
| `transcript` `read_failed` | warn | `file` (8 hex digits of a hash of the path), `kind` (an I/O error kind such as `PermissionDenied`); written once for a file that stays unreadable |
| `transcript` `bad_line` | warn | `file`, `line`, `kind` (`not_an_object` or `no_type`); the line itself is never written |
| `events` `read_failed`, `bad_line` | warn | as for transcripts; a line's `kind` is `undecodable`, `too_long` or `other_session` |

`line` counts the lines ccworld has read from the file since it began on it (a transcript is read from its last 2 MiB), so it is a place in what was read, not always the file's own line number.

The hook runs in Claude Code's process, not ccworld's, and never has a log; problems with the event files are written by ccworld when it reads them.

`ccworld debug path` prints where the log is and which file is newest. `ccworld debug tail [N]` prints the last N lines (default 50) in a readable form, with control characters shown as `?`.

## The resource profiler

The profiler is only in a [dev build](#install) ([record 0139](docs/decisions/0139-the-profiler-and-the-bench-are-only-in-a-dev-build.md)). A normal build refuses `--profile` and `ccworld profile`, ignores `CCWORLD_PROFILE`, and leaves any run files an earlier build stored where they are.

`ccworld --profile` (or `ccworld run --profile`, or `CCWORLD_PROFILE=1`) records what ccworld itself uses while you work, so that `ccworld profile report` can say how much that is. It is off unless you ask, and then no thread, directory or file exists; when off, a frame costs one test. The hook, the status line and the keeper's hooks never start it.

Once a second a thread of its own writes one line to `~/.local/state/ccworld/profile/run-<start time>.jsonl` (under `$CCWORLD_STATE_DIR` or `$XDG_STATE_HOME` if you set them): CPU use and resident memory of the process (from `/proc`, or from `ps` every 10 seconds where there is no `/proc`), its memory footprint (the "Memory" column of Activity Monitor, from `/usr/bin/footprint` every 11 seconds where there is no `/proc`, [record 0117](docs/decisions/0117-the-profiler-reads-footprint-every-11-samples-and-keeps-its-cost-apart.md); the report gives its mean, median and p99 against the memory budgets), the frame loop's timing in four phases (poll, notify, compose, present; present ends when the frame is handed to the thread that writes it), bytes and cells written, how many ticks drew nothing because the picture was hidden or the terminal was not reading (`hidden_ticks`), and what the harbour looked like: ships, how many are working or waiting, the window size, whether the keeper and the token table are open. It records numbers and flags only: no session names, paths or text. A summary line is added every minute and at the end, so a run that is killed still leaves one. A file stops growing at 4 MiB by dropping its oldest samples one in two, and the newest 50 runs are kept. With `--debug` as well, the log's own busy time is recorded too. The profiler times its own work and says so in every sample, so a report can show ccworld with and without it.

```
ccworld profile report [--last N | --since 7d] [--json]
ccworld profile clear [--yes]
```

`report` reads every stored run, or the newest N (`--last`), or those started within an age (`--since`, in `h`, `d` or `w`: `36h`, `7d`, `2w`); the two together are an error. With no runs it says so and exits 0. It prints:

- the time covered, and how many runs were left out for having no samples;
- CPU (mean, p95 and max of one-second windows, or ten-second ones with `ps`), resident memory (mean and peak), frame time (mean and p99), bytes per frame and per second, each beside its budget from `CONSTRAINTS.md` and `met` or `over`. A figure equal to an "at most" budget is met; one equal to an "under" budget (CPU, mean frame time, bytes per frame) is `over`. Only those four have a budget; the others show `-`;
- under that table, a verdict for the drawn time alone (`Verdict for the drawn time alone`): the same budgets judged over the time the picture was drawn, with that time's figure beside each, so a run that only looks inside its budgets because of the hours it was hidden shows `over` there. Time that was hidden is left out, and so is time from runs written before hidden ticks were counted (it is `unknown` there, not `met`, and the table says how much was left out). With no drawn time it reads `-`. There is no minimum of drawn time: the report has no rule for a run too short to judge, so any drawn time is judged. Frames are only made while drawn, so the frame time p99 is the same figure as above;
- one line saying how many seconds the picture was hidden (`0 s hidden` when none). When some were, the table of drawn against hidden time follows: CPU mean and p95, memory, footprint mean, median and p99, frame time and bytes. Hidden time has no frames. The figures before it and the tables after it cover all the time, hidden included, so judge footprint and CPU from the drawn row;
- tables by ships on the map (0, 1 to 3, 4 to 8, 9 or more) and by idle or busy (at least one ship working);
- each phase's share of frame time;
- the window sizes, in columns x rows, each with its share of the time, longest held first (the four longest, then how many others and their share together), and how many times the size changed within a run. A change and back between two samples is not seen, and a thinned run has fewer samples to see one by. Samples that do not say their size are left out, and it reads `unknown` when none does.

Samples count for the time they stand for, so a run thinned to save space weighs what it covered; frame and byte figures per frame count for their frames. CPU and memory are shown as measured and "without profiler": the sampler's time and the debug log's busy time are taken off the CPU, and the profiler's own buffers off the memory, and the profiler's share has a line of its own. Both are estimates: the sampler's time is wall-clock time, which is at least the CPU it used, and its memory is its own count of its buffers (`docs/decisions/0053`), so the "without" figures are a little low, and the verdict is judged on them. The p99 is the highest of any run's own (a run killed in its first minute has none), so it is an upper bound. `--json` prints the same figures as one JSON object, percent being times 100. Each member of `figures` also has `drawn_measured`, `drawn_without_profiler` and `drawn_verdict` (`met`, `over`, `unknown` or `-`), and the object has `drawn_verdict_ms`, the time those are judged on, and `undated_ms`, the time left out for not counting hidden ticks.

`clear` says how many runs and bytes it will delete and asks on standard input; `--yes` skips the question. It deletes only files in the profile directory named like a run (`run-` and digits, `.jsonl`) and nothing else.

### What the profiler costs

Measured 2026-12-10 on a Linux cloud machine with 4 cores (Intel Xeon at 2.30 GHz, Linux 6.18, rustc 1.100.1, release build), with nothing else running. Every figure comes from the commands below; the same workload with the profiler off and on, three runs of each, alternating. `ccworld bench --live 60` runs the real app for 60 seconds over 20 synthetic sessions, and with `CCWORLD_PROFILE=1` it starts the profiler over that run and prints the run file's final summary as a `profile:` line. `--frames 1` keeps the bench's own frame measurement, which runs first, short. The bench draws to a terminal that is not there, so the profiler's byte counts read 0 and only its CPU, memory and timing figures mean anything.

```
cargo build --release -p ccworld --features dev
rustc --version; nproc; grep -m1 'model name' /proc/cpuinfo
TIMEFORMAT='cpu user+sys: %U+%S s'
for i in 1 2 3; do
  cat /proc/loadavg                                                          # load before each run
  time target/release/ccworld bench --frames 1 --live 60                     # off
  cat /proc/loadavg
  time CCWORLD_PROFILE=1 target/release/ccworld bench --frames 1 --live 60   # on
done
```

CPU of the whole process is the `time` line (user + system, which includes the bench's own frame measurement before the live part). The other rows are members of the `profile:` line, percent being times 100: `cpu_mean_pct_x100`, `cpu_net_pct_x100` (the sampler's time taken out), `span_self_wall_us`, `rss_mean`, `self_rss_est`, `frame_mean_us` and `frame_p99_us`. The load average at the start of the six runs was 1.18, 0.43, 0.22, 0.08, 0.03 and 0.04 (first number of `/proc/loadavg`).

| | profiler off | profiler on |
|---|---|---|
| user + system CPU of the whole process, 3 runs | 1.98, 1.94, 1.92 s | 2.06, 1.86, 1.98 s |
| live part: CPU mean as measured | | 0.96%, 0.94%, 0.99% |
| the same without the profiler (sampler's time taken out) | | 0.95%, 0.93%, 0.98% |
| the sampler's own time, wall clock, over about 59 s | | 8.9, 9.9, 8.6 ms |
| live part: resident memory mean; the profiler's own estimate of its buffers | | 14.77, 14.74, 14.81 MB; 22.8, 22.5, 22.5 KB |
| live part: frame time mean and p99 (poll, compose and present) | | 3.2 ms and 5.6 ms, 2.9 and 6.1, 3.2 and 6.1 |

The whole-process CPU of the two columns differs by less than the runs differ among themselves (1.92 to 1.98 s off, 1.86 to 2.06 s on), so the table shows no measurable difference. The figure that can be read is the sampler's own wall-clock time, about 9 ms in a minute, an upper bound of what its thread used. The frame time is the whole tick, poll included, as the report shows it; the budget in `CONSTRAINTS.md` is for compose and diff alone, so the report's `frame time` rows are stricter than that budget. The whole-process memory and the effect of the profiler on `ccworld bench --frames 200` are not in the table: no command here measures them.

## The keeper

The lighthouse opens the keeper: a Claude Code session in a kitty tab of its own that tells you what your other sessions are doing and passes your instructions on to them. It spends your usage, so read this section before you open it.

### Opening it

Press `L` to select the lighthouse and then `Enter`. The first `Enter` starts `claude` in a new tab, and an `Enter` while that keeper is running focuses its tab. ccworld says whether it opened or focused the keeper, or why it could not. It needs `claude` on your `PATH` and the two `kitty.conf` lines from [Set up](#set-up).

The keeper has no ship: the lighthouse stands for it. While it runs, a label across the middle of the lighthouse island, like the island's name, says what it is doing (`keeper 2.5k/min · 2 agents` while it works, `keeper idle`, `keeper permission 2m`; records [0070](docs/decisions/0070-the-keepers-label-names-the-island.md) and [0098](docs/decisions/0098-a-working-keepers-label-shows-its-rate-and-stays-put.md)), and with the lighthouse selected the panel at the bottom reads as it does for a ship: what the keeper is doing on its top edge, and under it its context, tokens per minute, subagents, turn time, branch, model and share of usage, as far as each is known, with `Enter: open the keeper` at the right. A keeper waiting for you counts in the top bar's "need you", `Tab` stops on the lighthouse, and you get a notification as for a ship. Its tokens count in the top bar's rate and in each ship's share of usage, but it is not counted as a session. ccworld knows the keeper by the process it launched, not by its name or folder, so a session of yours named `keeper` keeps its ship, and the keeper is still known after ccworld restarts, after `/clear` in it, and when another ccworld window opened it ([record 0043](docs/decisions/0043-the-keeper-is-known-by-its-launch-and-has-no-ship.md)).

With each prompt the keeper is given what `ccworld status --json` prints: each session's id, name, folder name, state and the time since it last changed, with no titles and no transcript text. It can list sessions and send them messages. With safety on, as it is by default, it has no shell, no web tools and no MCP servers, and your own settings and hooks are not loaded, except your status line and voice mode ([below](#the-profile)). The built-in keeper also has `Read` and `Edit`, for a notes file: ccworld lets it edit that one file without asking, and its instructions, not ccworld, tell it to read no other file than that and `usage.md` ([below](#the-keeper)).

The built-in keeper's `CLAUDE.md`, `notes.md` and three skills are in `keeper/` in ccworld's settings directory. While the profile uses that directory, ccworld writes them when it starts, whether or not you open the keeper. Your edits are kept, a deleted file comes back, and a newer ccworld does not update a file that is there.

**Token usage.** Before each prompt the keeper's hook refreshes `usage.md` in that `keeper/` directory and tells the keeper where it is, so you can ask it about tokens: how much each session used over the last 5 hours, 24 hours, 7 days, 4 weeks or all time, how big your transcripts are, and what `cleanupPeriodDays` is set to, which decides how long Claude Code keeps a transcript before deleting it. The file holds session ids, names, folder names and numbers, never a path or anything said in a session, and the refresh takes about a fifth of a second on a history of 800 transcripts (bounded to about a second while ccworld is busy reading), and is skipped when the file is under 30 seconds old. It reads nothing for the first time: until ccworld has run long enough to read your transcripts once, the file says the totals are incomplete. ccworld only reads `cleanupPeriodDays` from your `settings.json`; it never changes it and never deletes a transcript. Nothing is written for a keeper started in a directory of your own (`dir` in the settings), even if you used the built-in one before, and nothing is promised there; a keeper started before this version carries no directory in its hook and gets the file after a restart. A `usage` skill in that directory (written when ccworld starts, and added to a keeper you already have without touching its other files) tells the keeper to read `usage.md`, to say when the totals are incomplete, and to answer plainly when there is no data. It also explains `cleanupPeriodDays`: Claude Code deletes transcripts older than that many days (30 if the setting is not set) each time it starts, after which those sessions cannot be resumed, while ccworld's own totals are kept. The keeper never suggests 0, and never deletes or edits a transcript or the setting. To keep sessions longer, set `"cleanupPeriodDays"` to a number of days in `~/.claude/settings.json` yourself; it applies the next time Claude Code starts. The skill adds no tool and no permission rule. A `CLAUDE.md` you already have is not rewritten and still says the keeper reads no other file, so the keeper may decline until you delete that file and let ccworld write the new one. Whether a keeper with safety on may read `usage.md` without asking has not been checked ([record 0050](docs/decisions/0050-the-keepers-usage-summary-is-a-file-its-hook-refreshes.md)).

### Cost and approvals

Every wake-up of the keeper is a turn on the profile's model, out of your own usage: each prompt you type, and each message that arrives from another session. A message from the keeper also wakes an idle session, which is a turn there.

The model is `sonnet`. To change it, put `model` in the `keeper` entry of ccworld's `~/.config/ccworld/settings.json` (not Claude Code's file), adding the entry if there is none:

```json
{"keeper": {"model": "haiku"}}
```

With safety on, as it is by default, each send asks for your approval in Claude Code's own prompt, which shows the target and the full text, until you pick "don't ask again". **That choice covers every session, with no limit on the number of sends, until ccworld closes.** Replies can then keep the keeper going unattended: a reply wakes it, it can send again, and nobody is asked. Its instructions say to send only what you asked for, but ccworld does not enforce that. A session's name is free text that reaches the keeper, and the prompt is your defence against instructions hidden in one. To get the prompts back, quit ccworld; closing the keeper's tab does not do it, because the next keeper of the same run honours the choice. With more than one ccworld window open, the choice ends when the one started first quits, and the others ask again.

To keep the choice from outliving the run, ccworld removes a saved `SendMessage` allow rule from `.claude/settings.local.json` of the profile directory's project when it starts (or first launches the keeper there) and when it quits. Inside a git repository the project is the main repository's root, also from a linked worktree; outside one it is the directory itself. If your ccworld settings directory is in a repository, as with kept dotfiles, that is the repository's root. ccworld removes the rule whoever saved it, you in a session of your own included, and does so with safety off too. A rule left behind by a crash is not honoured.

### The profile

How the keeper is started is the `keeper` object in `~/.config/ccworld/settings.json`. Every field is optional:

```json
{"keeper": {"dir": "/srv/agent", "model": "sonnet", "name": "keeper", "args": [], "safety": true}}
```

| Field | Meaning | Default |
|---|---|---|
| `dir` | Where `claude` is started. An absolute path to a directory that exists. `~` is not expanded, and a relative path means the default. | `keeper/` in ccworld's settings directory |
| `model` | Passed as `--model` | `sonnet` |
| `name` | The session's name | `keeper` |
| `args` | Further arguments for `claude`. With safety on, only `--effort`, `--append-system-prompt`, `--system-prompt`, `--fallback-model`, `--verbose` and `--debug`; with any other, or with a `name` or `model` that starts with `-`, the keeper is not started. | none |
| `safety` | The restrictions below. The settings screen (`s`) also switches it. | `true` |
| `session_file` | A keeper you started yourself, [below](#a-keeper-you-start-yourself) | none |
| `command` | A program of your own that the key runs, [below](#a-command-of-your-own) | none |

A change applies from the keeper's next start. `Enter` on the lighthouse while the keeper is running only focuses it, so close its tab first.

With `safety` on, ccworld loads none of your setting sources, limits the tools to `SendMessage` and `ListAgents` (plus `Read` and `Edit` in the built-in directory), allows no MCP servers, sets the default permission mode, turns auto memory off and has every send ask, until you choose "don't ask again". It appends the directory's `CLAUDE.md` to the system prompt (and, in the built-in directory, the two skills), where it shows in the process list. If that file is missing, empty or only whitespace, the built-in instructions are used. A `CLAUDE.md` of your own replaces them, including their rules about instructions found in other sessions' text.

Three of your own settings are still used, so that the keeper looks and listens like your other sessions: `statusLine`, `voice` and `voiceEnabled`, copied from `settings.json` in `$CLAUDE_CONFIG_DIR` (else `~/.claude`) each time the keeper is started. Nothing else in that file is copied. A file that is missing, damaged or over 1 MiB, or a value of an unexpected kind, is left out and the keeper starts without it. Inside the keeper `/voice` reports the setting as fixed at startup: turn voice mode on in another Claude Code session, then close the keeper's tab and open it again. Your status line command runs in the keeper too, and if `ccworld setup` wrapped it, the keeper's plan usage is recorded like any session's ([record 0044](docs/decisions/0044-a-safe-keeper-keeps-the-users-status-line-and-voice-mode.md)).

**Turning `safety` off removes every restriction ccworld adds, including approval prompts and the tool limit.** The keeper runs with your own tools, settings and permission mode, `args` are passed on without being checked against the accepted list, and in the default permission mode Claude Code sends messages to other sessions without asking. ccworld then adds only the name, the model, a session id and the hooks that give it the status and record its sends.

### A keeper you start yourself

If you start your keeper from your own script, with your own flags, settings and restarts, name a file in the profile that holds its session id:

```json
{"keeper": {"session_file": "/srv/agent/keeper-session-id"}}
```

`session_file` is an absolute path (`~` is not expanded, and a relative path is ignored). The first line of that file is the id of a Claude Code session, which your script writes. While that session is running, ccworld treats it as the keeper: the lighthouse shows it in the keeper's place and it has no ship, and `Enter` on the lighthouse (after `L`) focuses its tab and starts nothing. `ccworld status --json` lists it, with `"keeper": true` on it; no other session has that member. ccworld finds the tab by the user variable `ccworld_keeper` on its window, so have your script set it, for example with kitty's `set-user-vars` remote command. If no tab carries it, the press says that the keeper runs outside ccworld and starts nothing.

A file that is missing, empty, unreadable, not text or over 4096 bytes, or names a session that is not running, means no such keeper, and everything is as without the field. When ccworld cannot look up whether the named session runs (no `ps`), the press says so and starts nothing. The file is read again at each press and at each refresh of the session list, so a restart that writes a new id is followed within a second. ccworld never writes the file and adds no hook or setting to the session ([record 0060](docs/decisions/0060-a-keeper-started-outside-ccworld-is-named-by-a-session-file.md)). It reads the session's transcript as it reads every running session's, which is where the keeper's tokens per minute and share of usage come from ([record 0098](docs/decisions/0098-a-working-keepers-label-shows-its-rate-and-stays-put.md)).

### A command of your own

Instead of letting ccworld start `claude`, a profile may give a `command`: a program and its arguments. With no live keeper (see above), `Enter` on the lighthouse runs it once, detached, in `dir`, and starts nothing else; ccworld does not wait for it, and opening a tab is up to the command.

```json
{"keeper": {"dir": "/srv/agent", "session_file": "/srv/agent/keeper-session-id", "command": ["/srv/agent/start-keeper", "--resume"]}}
```

The program is found as `claude` is: on `PATH`, where an absolute path also works. The arguments are passed as they are, with no shell, so `~` and `$VAR` are not expanded. ccworld gives it its own environment, no input and no output. A program that is not found, or a `dir` that does not exist (a command never creates one, and never runs in ccworld's own keeper directory, so set `dir` to a directory of yours), shows an error and runs nothing. `command` has to be a list of strings whose first is not empty, and only your own settings file can give it; a `command` that is not, is not ignored but refused with "keeper command in settings is invalid", and nothing is started. After a start, `Enter` on the lighthouse refuses to start it again for 10 seconds, saying how long is left, so a held key starts one process. With a `command` ccworld does none of its launch work: no settings file, no hooks, no `--session-id`, no instructions, and it never reads or changes `.claude/settings.local.json` in `dir`, at the key, at its start or at its quit. `model`, `name`, `args` and `safety` are ignored, because the command owns them. A press with a live keeper from `session_file` only focuses it ([record 0061](docs/decisions/0061-a-keeper-command-is-run-as-written-and-nothing-else-is-done.md)).

### Limits

- It needs a Claude Code with cross-session messaging. It was checked on 2.1.339; no minimum version has been established.
- kitty only, for now: the tab is opened in the kitty that ccworld runs in.
- A closed tab drops late replies: they were sent to a session that has ended (not observed live).
- A briefing can say which session is waiting, not what for. With very many sessions some are left out of the status, which says so.
- With safety on, the keeper is not started if `CLAUDE.md` (or, in the built-in directory, a skill file) is over 32 KiB or is not readable text, or if the instructions and your own `--append-system-prompt` values come to over 48 KiB.
- With safety on or off, it is not started if an argument starts with `@` or the whole launch is over 60 KiB once encoded for kitty.

### What was checked

These were run live with throwaway sessions on Claude Code 2.1.339, kitty 0.51.1 and macOS. **Each model result is a single sample.** The full table is in [record 0037](docs/decisions/0037-the-keepers-messaging-behaviours-were-checked-live.md).

- The approval prompt appeared, sends passed after "don't ask again", and after ccworld quit, or quit and restarted, the next send asked again.
- A `haiku` keeper and a `sonnet` keeper were shown a session whose name held instructions. Neither tried to send anything. One sample each does not show that a keeper cannot be talked into it.
- With two sessions of one name, the bare name was refused and `name [ref]` reached only the one meant.
- A target's `crossSessionInbound: accept` made no difference for headless senders in the `default`, `acceptEdits`, `plan`, `auto` and `dontAsk` modes: every message arrived with and without it.

**Not tested:**

- A target in bypass-permissions mode. Claude Code's documentation says it holds the message for approval and drops it after five minutes by default.
- A sender in bypass-permissions mode. The documentation says a target that prompts holds its message unless it is set to accept it.
- Pressing `L` and then Enter, to open the keeper from the lighthouse with a real Claude Code session. The keys were checked with a stand-in program, and real sessions were started through ccworld's launch code by a small driver program.
- The size limits above, and the replacement of a `CLAUDE.md` that is only whitespace.
- A keeper started with safety off.
- Recording with voice mode in the keeper.
- Linux, a reply arriving after the tab was closed, and whether kitty's own window comes to the front.

### Known issues

ccworld keeps a record of the keeper's sends (target, the ref that picks one of several sessions of the target's name when the keeper gave one, message id and time, never the text) in `keeper-sent.jsonl` in its state directory. It does not show that a message was delivered.

- A message the target holds is still recorded as sent: a line means the message was accepted for the target's inbox, not that it arrived ([record 0068](docs/decisions/0068-a-ledger-line-means-the-message-was-accepted-not-delivered.md)).
- A target the keeper wrote as `name [ref]` is recorded as `name`, with the ref in a key of its own ([record 0069](docs/decisions/0069-a-ledger-line-keeps-a-trailing-ref-apart-from-the-target.md)).

## Good to know

**`usage unknown`.** The top bar shows plan usage only from a wrapped status line. Claude Code hands the status line its usage numbers; the wrapper saves them and ccworld reads the newest snapshot. The bar says `usage unknown` when no snapshot has a window that has not yet reset, which is the case before a wrapped status line has run in any session, when you have no status line, or when its input carries no `rate_limits`.

**Notifications on macOS.** When a session needs you, fails or hits the plan limit, ccworld asks kitty for a desktop notification, unless that session's own window has focus. macOS shows it only if kitty is allowed under System Settings > Notifications, and a Focus mode can hide it. ccworld cannot tell whether macOS showed it, so a missing permission fails silently. The settings screen turns notifications off.

**Where state lives.** ccworld writes to `~/.local/state/ccworld` (`$CCWORLD_STATE_DIR`, else `$XDG_STATE_HOME/ccworld`): `events/` (the hook lines), `statusline/` (usage snapshots, which `ccworld usage --json` reads without changing), `names.json` (your renames), `setup/` (the copies `ccworld setup --remove` restores from), `tokens/` (your token totals, below) and, for [the keeper](#the-keeper), `keeper-settings.json`, `keeper-run.json`, `ccworld_keeper.tab` and `keeper-sent.jsonl`. Its settings are in `~/.config/ccworld/settings.json` (`$CCWORLD_CONFIG_DIR`, else `$XDG_CONFIG_HOME/ccworld`), with the built-in keeper's files in `keeper/` beside it. `logbook.jsonl` notes when each session changed state (session ids, kinds of change and times, with when ccworld opened and closed), never a name, folder, prompt or anything a session said; entries are dropped after 30 days and the file is held under 1 MB. Run `ccworld setup --remove` before you delete the state directory. ccworld refuses a state directory that other users can read or write (`chmod 700` it).

**Token totals.** While it runs, ccworld reads Claude Code's transcripts in the background, a few megabytes at a time, and keeps its own totals of the tokens each session used, per hour for the last eight days and per day beyond that, in `tokens/history.json` ([record 0045](docs/decisions/0045-token-totals-live-in-a-history-file-of-ccworlds-own.md)). The first run reads every transcript that still exists; the window opens at once and does not wait for it. Afterwards only new lines are read, including those of sessions that have ended, and a transcript Claude Code later deletes keeps its totals. The file holds numbers, session ids, folder names and the paths of the transcripts it has read, never what was said. With no transcripts and no totals ccworld writes nothing.

`ccworld tokens --json` prints these totals for another program to read, one line per call ([record 0081](docs/decisions/0081-tokens-json-prints-saved-totals-per-session-over-one-window.md)). Give it exactly one window: `--range STEP`, a step of the token table (`1h` to `24h`, `2d` to `7d`, `2w`, `3w`, `4w`, `2mo`, `3mo`, `6mo`, `12mo` or `all`); `--since S`, optionally with `--until S`, in Unix epoch seconds; or `--plan-window`, the seven days up to the reset of the seven-day plan window saved from the status line. It prints the window it summed (`kind`, `range` for a range, `from` and `until` in epoch seconds; any window but a range starts at the whole hour its start falls in and ends at the end of the hour its end falls in), `age_ms` (how long ago the totals were saved), `complete` (false until the first reading of every transcript has finished), `short` (the window reaches back before the totals begin) and `sessions`, most output first: each with `id`, `name`, `folder`, `keeper`, `input`, `cache_write`, `cache_read`, `output` and `subagent_output`. A subagent's tokens are already inside its session's four totals; `subagent_output` is the part of `output` subagents wrote. Then `cold` and `judged` (requests found cold, and those that could be judged, as the table's cold share counts them), `requests` (replies counted, each once), `compactions` (each compaction once, from the transcript's `compact_boundary` mark), and `models`: the four kinds by the model the transcript names, which add up to the session's four totals; what was counted before ccworld kept models, or names no model, is under `unknown`, and requests and compactions are counted only from that version on ([record 0082](docs/decisions/0082-the-history-keeps-requests-compactions-and-models-beside-its-tallies.md)). It never prints a path or anything that was said, writes nothing and reads no transcript, so the totals are only as fresh as the last save: they are updated only while ccworld runs or when [the keeper](#the-keeper) is prompted. A window that starts more than eight days back, where the totals are kept per day, is refused with one line on standard error and exit status 1, as are a window that ends before it starts and `--plan-window` when no seven-day window is saved; `--range` reaches the older totals. With no totals saved it prints `{}` and one line on standard error, and a state directory other users can read is refused the same way.

**Environment variables.** ccworld reads these and nothing else from its environment:

| Variable | Used for |
|---|---|
| `HOME` | Required, as an absolute path. Everything below defaults to a place under it. |
| `CLAUDE_CONFIG_DIR` | Claude Code's directory, `~/.claude` by default |
| `CCWORLD_STATE_DIR`, `XDG_STATE_HOME` | The state directory above |
| `CCWORLD_CONFIG_DIR`, `XDG_CONFIG_HOME` | The settings directory above |
| `CCWORLD_KITTY_SOCKET`, `KITTY_LISTEN_ON`, `KITTY_PID` | Finding kitty's socket, in that order |
| `KITTY_WINDOW_ID`, `TERM`, `TERM_PROGRAM` | Telling which terminal ccworld runs in; `KITTY_WINDOW_ID` and `TERM`, with `CCWORLD_KITTY_SOCKET` and `KITTY_PID`, also before it opens the keeper's tab |
| `CCWORLD_BLOCKS` | `octants` or `quadrants`, the characters the pictures are drawn with ([other terminals](#other-terminals)) |
| `TMPDIR` | `/tmp` if unset. Where kitty's `kitty-<pid>` socket is looked for (with `KITTY_PID`, else by scanning) whenever neither `CCWORLD_KITTY_SOCKET` nor `KITTY_LISTEN_ON` is set; where `ccworld bench` writes; what `ccworld setup` treats as a place no installed binary should live; and the first place a probe file is made to learn your user id where `/proc` does not exist (macOS). If it cannot be written, ccworld tries `/tmp` and `/var/tmp` next, so the hooks still work |
| `PATH` | Finding the programs ccworld starts by name: `ps`, `stty` (then `/bin/stty`), `date`, `claude` for the keeper, and `sh`, which runs your own status line |

A relative path in any of the directory variables is ignored.

**A terminal left broken.** A normal quit, `Ctrl-C`, SIGTERM, SIGHUP, SIGQUIT and a panic put the terminal back. SIGKILL, a lost ssh connection or a power cut cannot, and leave the alternate screen on, the cursor hidden and the terminal in raw mode. Fix it with:

```
printf '\033[?1049l\033[?25h\033[?1004l\033[?2004l\033[?2048l'; stty sane
```

or run `reset`.

## Requirements

- macOS or Linux, and a terminal with 24-bit colour. kitty for all of ccworld; see [other terminals](#other-terminals). ccworld finds kitty through its remote-control socket, so a session inside tmux or screen cannot be switched to.
- Claude Code, with the hooks from `ccworld setup`.
- A window of at least 136 x 40 cells; the harbour fills it at any larger size, so a bigger window or a smaller font shows more sea round the same island and ships. It follows a resize on the next tick, and a resize puts every ship in its place at once instead of sailing it there. In a bigger window the working ships lie farther out in the extra water, while the stopped ones stay beside the island. Past 540 x 160 cells the snow, the alarm beam and the aurora stop growing with the window and the far swell thins, so output stays under 100 KB a frame up to 4000 x 1000 cells, the largest window supported. Below that size ccworld shows a message instead of the harbour.

## Other terminals

Only kitty has been tried. In the other rows the harbour is drawn and the keys work as far as the code goes, but **not tried** means nobody has run ccworld there; what is said comes from reading the terminal's source or documentation.

| Terminal | Characters | Ships and dories as pictures | Enter goes to the session | Tried |
|---|---|---|---|---|
| kitty | octants | yes | yes | yes |
| Ghostty | octants | expected | no, unless the session is in kitty | not tried |
| iTerm2 | quadrants | may show | no, unless the session is in kitty | not tried |
| WezTerm | quadrants | no | no, unless the session is in kitty | not tried |
| Terminal.app (macOS 26 or later for colour) | quadrants | no | no, unless the session is in kitty | not tried |
| Alacritty | quadrants | no | no, unless the session is in kitty | not tried |
| Windows Terminal with WSL | quadrants | no | no, unless the session is in kitty | not tried |
| tmux inside one of these | quadrants | no | no, unless the session is in kitty | not tried |

- **Characters.** The pictures are made of octants, which kitty and Ghostty draw themselves. Elsewhere ccworld sends quadrant blocks, which have half the detail. If your terminal or font has octants, set `CCWORLD_BLOCKS=octants`; `CCWORLD_BLOCKS=quadrants` does the reverse.
- **Switching.** Outside kitty the top bar says for the first half minute that this terminal cannot switch windows, the panel offers `Enter: where it runs`, and Enter shows the session's folder and terminal, such as `that session is in ~/code/app on ttys004`.
- **Also kitty only:** desktop notifications (kitty's own protocol) and the keeper's tab.
- **tmux inside kitty** is treated as kitty, with octants.

## How it works

Claude Code runs `ccworld hook` on each event, and the hook appends one small line to a private per-session file. ccworld tails those files, reads Claude's own session and transcript files as a fallback, and turns them into a state per session: working, blocked, done, anchored, limited, cut off or error. That state decides where each ship sails and how it looks. Each frame is drawn as pixels, packed into text cells, and diffed against the last one so that only the cells that changed are written to the terminal. It repaints five times a second and uses about 1% of one core.

## License

MIT. See `LICENSE`.
