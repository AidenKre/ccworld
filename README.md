# ccworld

## First run

- Window size: the coarse picture needs 136 x 40 cells, the fine one 272 x 80 cells with
  kitty's text sizing. At a normal font size ccworld runs coarse. Make the window at least
  136 x 40 before you start it.
- `ccworld setup` adds ccworld's hooks and its status line to Claude Code's settings. It shows
  what it will change and asks first (`--yes` skips the question). `ccworld setup --remove`
  puts the settings back exactly as they were.
- ccworld finds kitty through its remote-control socket. Add these two lines to `kitty.conf`:

  ```
  allow_remote_control socket-only
  listen_on unix:kitty
  ```

  They take effect the next time you start kitty, at a time of your choosing. ccworld never
  touches your running kitty.
- A Claude Code session that was started before `ccworld setup` has no hooks. ccworld shows
  `no hooks in this session` for it and falls back to the files Claude writes.
