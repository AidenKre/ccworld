//! The text `ccworld help` prints.
//!
//! Must not know: how the arguments are parsed.

/// One line per command, plain words, at most 100 columns each.
pub const USAGE: &str = "\
usage: ccworld [command]
  ccworld, ccworld run          show the fleet of Claude sessions
  ccworld demo                  a made-up harbour to look at; needs no setup
  ccworld [run] --debug         the same, writing a debug log (CCWORLD_DEBUG=1 or trace does too)
  ccworld [run] --profile       the same, sampling CPU and memory (CCWORLD_PROFILE=1 does too)
  ccworld profile report [--last N | --since 7d] [--json]   what the stored profile runs add up to
  ccworld profile clear [--yes]   delete the stored profile runs, after asking
  ccworld debug path            print where the debug log is kept and its newest file
  ccworld debug tail [N]        print the last N lines of the debug log (N 1-10000, default 50)
  ccworld hook                  record a Claude hook event read from standard input
  ccworld keeper-hook WHICH     run a keeper hook: approval DIR, status DIR or sent
  ccworld statusline [-- CMD]   print the status line, running CMD first if given
  ccworld setup [--remove] [--yes]   add (or with --remove, take out) ccworld's settings
  ccworld status --json         print the live sessions and their state as JSON
  ccworld usage --json          print the saved plan usage as JSON (resets_at in epoch seconds)
  ccworld tokens --json WHEN    token totals as JSON; --range R|--since S [--until U]|--plan-window
  ccworld telemetry serve [--port N]   file Claude Code's OpenTelemetry requests (N 1-65535, 4318)
  ccworld bench [--frames N] [--live SECS [--sessions N] [--busy]] [--fps 5|10] [--check] [--json]
                [--all | --quick | --snow | --scenario NAME] [--size COLSxROWS]
                                measure frame cost (N 1-10000, SECS 1-3600)
  --profile, profile and bench are only in a dev build (cargo install ... --features dev)
  ccworld --version, -V         print the version
  ccworld help, -h, --help      print this text";
