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
  is within 10%, while the mean over a run is exact to 10 ms. Every 5 seconds measured 0.15%
  of a core by the sampler's own clock, over the 0.1% target; every 10 seconds is half that.
- A run is `<state_dir>/profile/run-<start unix s, 10 digits>.jsonl`, mode 0600 in a private
  directory; a start already taken moves on a second. The newest 50 are kept. A file never
  passes 4 MiB: the next line first thins the file, dropping every second old sample from the
  oldest, then old summaries, never the first line, the last summary or the newest lines.
  Samples are one line a second; a `summary` is appended every 60 seconds and at the end, the
  last one wins, so a run killed with SIGKILL leaves one at most a minute old.
- A line is built from numbers, flags and words fixed in the program (`profile::line`), so no
  session name, path or text can reach it. Percentiles come from an eighth-octave histogram:
  a p95 or p99 is the top of its bucket, at most one eighth above the value and never above
  the largest seen, in 4 KB however long the run.
- The sampler times itself with the same clock: counters, reading (a `ps` child included),
  encoding and writing, the write of one line carried by the next. Each sample has
  `self_cpu_us` (that cycle), `self_total_us`, `self_ps_total_us` (the part spent waiting on a
  `ps` child) and `self_rss_est` (bytes its buffers hold), and, while a debug log runs,
  `log_busy_us` from `Logger::busy_ns`. The totals are running, so thinning loses nothing.
  A `summary` takes them over the stretch between its first and last reading as
  `span_self_us` (the sampler's own time in this process), `span_ps_us` (the child's, whose
  CPU is not in the process's) and `span_log_us`, and gives `cpu_mean_pct_x100` as measured,
  `cpu_net_pct_x100` with the sampler and the log taken out, and `self_pct_x100`, the
  profiler's share with its child.
- Fields with no source yet are written as they are: `token_table` and `token_worker_busy`
  are false, since the token table is not on this base; it sets them with
  `Counters::set_token_table` and `set_token_worker_busy`. A ship counts as waiting when it is
  blocked on the person or done with a turn they have not seen. Zoom is 2 for the fine picture,
  1 for the coarse, 0 for a window too small.

## Alternatives
- A `libc` call (`getrusage`): a dependency and `unsafe`, which the lint policy forbids.
- `ps` every second or every 5 seconds: about 7 to 10 ms of wall a call (`run_with_deadline`
  polls every 5 ms), so 0.15% of a core every 5 seconds, over the target.
- Sampling from the frame loop: it would add its own cost to the frames it measures.
- Exact percentiles from every frame: memory grows with the run.
- One file rewritten in place: a kill during the rewrite loses the run.

## Consequences
- Overhead, measured 2026-12-09 on an Apple M4 Pro with other agents' builds running (load
  average 4 to 7), release binaries, `ccworld bench --live 60` under `/usr/bin/time -l`, three
  interleaved runs each of the tree before this change (A), this tree with the profiler off
  (B) and on (C). `bench --live` never starts the profiler, so C used a throwaway patch, not
  committed, that starts it over the bench's temp state and prints its last line.

  | | A before | B off | C on (`ps` every 5 s) |
  |---|---|---|---|
  | instructions retired, billions | 10.561, 10.555, 10.537 | 10.577, 10.547, 10.548 | 10.587, 10.573, 10.576 |
  | `bench --frames 100` mean, p99 µs | 527/1858, 519/1820, 527/1874 | 567/2034, 523/1859, 509/1798 | 525/1886, 527/1856, 537/1895 |

  Off is within noise of before (+0.07% instructions, frame times inside the spread of A's
  own runs); on adds 0.2% instructions over off. User time spread 0.58 to 0.89 s in every
  column, so the instruction counts are the figure. The release binary grew from 3,049,760 to
  3,109,040 bytes (the patch included).

  The sampler's own figures from C's final summaries, every 5 s: 12 readings, 87.9 ms of `ps`
  wait and 2.2 ms in this process over 59.8 s, so 0.15% of one core with the child, 0.004%
  without. At every 10 s (two runs, constant changed afterwards): 6 readings, 59.3 and 59.7 ms
  of `ps` wait and 3.1 and 13.2 ms in this process, 0.10% and 0.12% with the child. That wall
  time is mostly waiting for `ps` to start and be polled; a `ps` call costs about 1.3 ms of
  CPU, so the CPU used is near 0.03%. Subtracting what the summary reports (`cpu_net_pct_x100`)
  moves the process from 0.68% to 0.67% and from 0.67% to 0.65%, inside the run to run noise.
  The `/proc` path (Linux) was not measured here; it reads two files a second.
- The report (#242) subtracts nothing it cannot find: every figure it needs is in the summary,
  and a run without `cpu_net_pct_x100` (fewer than two readings) has no CPU figures at all.
- Revisit if the 5 second `ps` spacing proves too coarse, or when the token table lands.
