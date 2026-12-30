# 0053. The profiler samples once a second on its own thread and times its own cost

Date: 2026-12-09
Status: accepted

## Context
The owner wants to know what ccworld uses in their own workflow, not on a synthetic bench,
from samples small enough to keep for weeks. A profiler that costs CPU would be measured as
part of what it measures, and the debug log (0051) has the same problem, so each has to say
what it spent. `ccworld bench --live` takes no CPU or memory figure itself: CONSTRAINTS.md
gets them from `/usr/bin/time -l` outside the process, and the standard library has neither.

## Decision
- The profiler is off unless `--profile` or `CCWORLD_PROFILE=1` asks. Only `run_fleet` reads
  them: the hook, the status line, the keeper's hooks and `status` never start one. Off, no
  thread, directory or file exists, and a frame costs one `Option` test: the tick reads the
  clock for its phases only if the profiler or the debug log wants them.
- The frame loop adds to relaxed atomics (`profile::Counters`) held by `App`; the sampler
  takes and resets them each second. The phases are the four the tick already times for
  `frame_overrun` (0052): poll, notify, compose and present, the last holding diff, encode and
  write, which are made inside the terminal adapter. Bytes written and cells drawn come from a
  new defaulted `Terminal::last_present`. Times are microseconds and CPU is percent of one core
  times 100, so no float is needed.
- CPU time and resident memory come from `/proc/self/stat` and `/proc/self/status` every second
  where `/proc` exists, and from `ps -o cputime=,rss=` through `sys::run_with_deadline` every
  10 seconds where it does not (macOS). A sample between two `ps` readings carries no CPU or
  memory field rather than a stale one; the run file's first line says which source it is and
  how often. `ps` counts CPU time in hundredths of a second, so one reading at 1% of a core
  is within 10%, while the mean over a run is exact to 10 ms.
- Every CPU percentage is an average over a window: the time between two readings, 1 second on
  `/proc` and 10 on `ps`. A sample that carries `cpu_pct_x100` also carries `cpu_window_s`,
  the window measured (longer than 10 when a reading failed in between), and the summary
  carries the nominal `cpu_window_s` beside its percentiles. `cpu_p95_pct_x100` and
  `cpu_max_pct_x100` are therefore percentiles and a maximum of window averages, not of single
  seconds: on macOS a spike of one second at 100% is a 10% window. `cpu_mean_pct_x100` has no
  such limit. Readers must say "window" when they quote either.
- A run is `<state_dir>/profile/run-<start unix s, 10 digits>.jsonl`, mode 0600 in a private
  directory; a start already taken moves on a second. The newest 50 are kept. A file never
  passes 4 MiB: the next line first thins the file, dropping every second old sample that
  read nothing from the oldest, then old summaries, then readings spaced out in time (0235),
  never the first line, the last summary or the newest lines.
  Samples are one line a second; a `summary` is appended every 60 seconds and at the end, the
  last one wins, so a run killed with SIGKILL leaves one at most a minute old.
- A line is built from numbers, flags and words fixed in the program (`profile::line`), so no
  session name, path or text can reach it. Percentiles come from an eighth-octave histogram:
  a p95 or p99 is the top of its bucket, at most one eighth above the value and never above
  the largest seen, in 4 KB however long the run.
- The sampler times itself with the same clock (`Instant`), which is wall-clock time and not
  CPU time: counters, reading (a `ps` child included), encoding and writing, the write of one
  line carried by the next. Wall time on a thread is at least that thread's CPU time, so
  every one of these figures is an upper bound of the thread's CPU, named `self_wall_*` for
  that reason. They do not hold what the `ps` call costs the process besides waiting: fork
  and exec, the thread that reads the pipe and the 5 ms polls of `run_with_deadline`. That
  is inside the `ps` figures, as wall time, and is not measured apart. Each sample has
  `self_wall_us` (that cycle), `self_wall_total_us`, `self_ps_wall_total_us` (the part spent
  in the `ps` call) and `self_rss_est`, and, while a debug log runs, `log_busy_us` from
  `Logger::busy_ns`. The totals are running, so thinning loses nothing.
- A `summary` takes them over the stretch between its first and last reading as
  `span_self_wall_us` (the sampler's time outside the `ps` call), `span_ps_wall_us` (inside
  it) and `span_log_us`, and gives `cpu_mean_pct_x100` as measured, `self_wall_pct_x100`
  (both sampler figures over the span, an upper bound of what the profiler's thread used) and
  `cpu_net_pct_x100`, the mean less the sampler's time outside the `ps` call and the log's
  busy time. The last is an estimate, not a bound: the wall time taken out is at least the
  CPU it stands for, which lowers it, and the `ps` call's CPU in this process stays in, which
  raises it. Quote the mean and `self_wall_pct_x100`, and `cpu_net_pct_x100` only as an
  estimate.
- `self_rss_est` is a high-water estimate of the bytes the profiler's own buffers took: the
  sampler's state, the histograms, the counters with the interval a take hands over, the
  longest line (twice) and what the run file kept or held while thinning (the survey of its
  lines, two read buffers and the longest line, which the allocator may keep). The thread's
  stack and the small buffers of one reading are not counted. A report sets `rss_peak` against
  it; `rss_peak` is only read at the readings, every 10 seconds on `ps`.
- The thread ends in one of two ways and the final summary says which: `"ended":"quit"` when
  the app stops it, `"ended":"panic"` when the sampling loop panicked. The loop runs under
  `catch_unwind`; the summary after a panic is written from the sampler's own state and calls
  none of its clock, reading or log closures, one of which may be what panicked, stamped with
  the time of the last sample that began. The guard waits for the thread at most three
  seconds (`JOIN_WAIT`), since the standard library cannot join with a limit and the thread
  says when it is done; past that the thread is left to end with the process, so quitting
  never waits on a stuck `ps` or write.
- `token_table` and `token_worker_busy` are set by the tick just before it records a frame,
  from the app's own state at that moment: `token_table` is whether the usage table is open,
  and `token_worker_busy` whether the token worker is still reading transcripts (started and
  not yet reporting every one up to date; an app without a worker has none busy). A
  ship counts as waiting when its
  activity is `Blocked`, whatever it waits for (a permission, a question, a plan, or a reason
  the session file does not give), or `Done`, a turn the person has not looked at; `Anchored`,
  `Limited` and `Error` ships are not. Zoom is 1 when the window holds the
  picture and 0 when it is too small. There is no `selected` field: the app selects a ship by itself whenever
  one exists, so it was true nearly always and said nothing.

## Alternatives
- A `libc` call (`getrusage`, thread CPU time): a dependency and `unsafe`, which the lint
  policy forbids. The only std-only CPU readings are the process's, from `/proc` or `ps`,
  and `/proc/thread-self/stat` counts in 10 ms ticks, too coarse for a cycle that takes about
  a millisecond.
- `ps` every second or every 5 seconds: about 6 to 8 ms of wall a call (`run_with_deadline`
  polls every 5 ms), which by the sampler's wall clock was 0.15% of a core every 5 seconds in
  an earlier measurement.
- Sampling from the frame loop: it would add its own cost to the frames it measures.
- Exact percentiles from every frame: memory grows with the run.
- One file rewritten in place: a kill during the rewrite loses the run.

## Consequences
- Overhead, measured 2026-12-09 on an Apple M4 Pro, macOS 27.2, with the shipped 10 second
  `ps` spacing, other agents' builds and checks running (load average 4 to 8, recorded per
  run), release binaries, `ccworld bench --live 60` under `/usr/bin/time -l`, three
  interleaved runs each of the tree before the profiler (A, the debug events branch), this tree
  with the profiler off (B) and on (C). `bench --live` never starts the profiler, so B and C
  are one binary with a throwaway patch, not committed, that starts it over the bench's temp
  state when `CCW_BENCH_PROFILE` is set and prints the last line of the run file.

  | | A before | B off | C on (`ps` every 10 s) |
  |---|---|---|---|
  | instructions retired, billions | 10.576, 10.588, 10.574 | 10.583, 10.580, 10.596 | 10.616, 10.590, 10.625 |
  | user + sys, s | 0.60, 0.87, 0.64 | 0.60, 0.61, 0.70 | 0.78, 0.60, 0.80 |
  | max resident set, MB | 30.0, 34.8, 28.6 | 28.3, 32.2, 34.6 | 30.7, 32.8, 35.0 |
  | `bench --frames 100` mean, p99 µs (A and the unpatched head) | 518/1857, 518/1826, 520/1828 | 522/1840, 518/1830, 517/1827 | not applicable |

  Off against before: +7 million instructions on the means (+0.07%), inside the 14 to 17
  million spread of either column, and the frame times are equal. On against off: +24 million
  on the means (10.610 against 10.586 billion, +0.23%), with the ranges overlapping (on's
  lowest, 10.590, is below off's highest, 10.596); the largest difference seen is 45 million.
  User plus system time varies from 0.60 to 0.87 s inside every column, so it cannot show a
  difference of milliseconds, and the maximum resident set varies from 28 to 35 MB inside
  every column, so it shows no difference either. The instruction count is the only figure
  with a spread small enough to look at. The `/usr/bin/time -l` figures include the reaped
  `ps` children (checked: 300 `ps` calls under `sh` added 0.38 s of CPU and 0.51 billion
  instructions, about 1.3 ms and 1.7 million instructions a call including the shell's fork),
  and six calls a minute are 10 million instructions of the 24 million. Taking the lowest
  rate the nine runs show, 12 billion instructions per CPU second, 45 million instructions
  are 4 ms: under 0.01% of a core over 60 seconds. This is an instruction count converted
  with a rate, not a measured CPU time, and it holds for this machine and this load. The
  release binary is 3,049,760 bytes before and 3,086,592 with the profiler, unpatched.

  The sampler's own figures, from the final summaries of the three C runs: 6 readings, and
  `self_wall_us` of 47.5, 70.8 and 62.5 ms over 59.8 s, which is 0.08%, 0.12% and 0.10% of a
  core as an upper bound; 45.8, 55.0 and 48.5 ms of that is the `ps` call, which is waiting
  for the child to start and the 5 ms polls, and only 1.4, 2.7 and 13.7 ms is outside it
  (`span_self_wall_us`). By the wall clock alone the profiler is therefore not shown under
  0.1% (two of three runs are at or above it); it is shown to be at most about 0.12% by that
  bound, and about 0.01% or less by the instruction counts, the second being the figure that
  is measured and the first the figure that cannot be less than the truth. The processes'
  own CPU in those summaries (0.35%, 0.54%, 0.64% over 50 s, from `ps` in 10 ms ticks, with a
  window of 10 s) moves by 0 to 3 hundredths of a percent when the sampler's time outside the
  `ps` call is taken out, which is inside the noise of the run. The `/proc` path (Linux) was
  not measured here; it reads two files a second.
- Earlier figures at a 5 second spacing (0.15% of a core by the sampler's wall clock) are
  not the shipped configuration and are not repeated here.
- The report (#242) subtracts nothing it cannot find: every figure it needs is in the summary,
  and a run without `cpu_net_pct_x100` (fewer than two readings) has no CPU figures at all.
- Revisit if the 10 second `ps` spacing proves too coarse for the CPU percentiles, or when the
  token table lands.
